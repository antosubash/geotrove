// The large-file run of run.sh: upload, convert, tiles and download, with interruptions.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { createReadStream, openAsBlob } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';

// The pages' own uploader, so that the run sends and resumes a file as a browser does.
import { startUpload, uploadFile } from '../../../app/resources/js/lib/uploader.ts';

const folder = process.argv[2];
const base = process.env.APP_URL ?? 'http://localhost:8000';
// The server holds the limit; it refuses a file that is too large.
const limit = { max_bytes: Infinity, max_size: 'the limit' };
const SERVICES = ['app', 'worker', 'convert-worker', 'convert', 'db', 'storage'];
const TILES = 200;
const TILES_AT_ONCE = 6; // as many as a browser asks one server for

const compose = (...args) => execFileSync('docker', ['compose', ...args], { encoding: 'utf8' }).trim();
const sql = (query) => compose('exec', '-T', 'db', 'psql', '-U', 'geotrove', '-tAc', query);
const MiB = (bytes) => `${Math.round(bytes / 2 ** 20)} MiB`;
const MB = (bytes) => `${Math.round(bytes / 1e6)} MB`;
const seconds = (since) => (performance.now() - since) / 1000;

// A browser's cookies and base address, which `fetch` in Node has not.
const cookies = new Map();
const plainFetch = globalThis.fetch;
globalThis.document = {
    get cookie() {
        return [...cookies].map(([name, value]) => `${name}=${value}`).join('; ');
    },
};
globalThis.fetch = async (url, init = {}) => {
    const headers = new Headers(init.headers);
    headers.set('cookie', document.cookie);
    const response = await plainFetch(new URL(url, base), { redirect: 'manual', ...init, headers });
    for (const cookie of response.headers.getSetCookie()) {
        const [pair] = cookie.split(';');
        cookies.set(pair.slice(0, pair.indexOf('=')), pair.slice(pair.indexOf('=') + 1));
    }
    return response;
};

async function post(url, body) {
    const token = decodeURIComponent(cookies.get('XSRF-TOKEN'));
    const response = await fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'text/html', 'x-xsrf-token': token },
        body: JSON.stringify(body),
    });
    assert.ok([302, 303].includes(response.status), `POST ${url}: ${response.status} ${await response.text()}`);
    return new URL(response.headers.get('location'), base).pathname;
}

async function signUp() {
    const email = `large-${randomBytes(6).toString('hex')}@example.org`;
    const password = randomBytes(24).toString('base64url');
    compose('exec', '-T', 'app', 'geotrove', 'settings:set', 'open_registration', 'true');
    await fetch('/register');
    await post('/register', { name: 'Large run', email, password, password_confirmation: password });
    compose('exec', '-T', 'app', 'geotrove', 'settings:reset', 'open_registration');
    // The run is not about email.
    sql(`UPDATE users SET email_verified_at = now() WHERE email = '${email}'`);
}

/** Runs a command in a service until stopped, and hands each line it prints to `read`. */
function follow(service, command, read) {
    // Killing `exec` leaves the command running in the service, so it ends itself when its input closes.
    const child = spawn('docker', ['compose', 'exec', '-T', service, 'sh', '-c', `${command} & cat; kill $!`]);
    let rest = '';
    child.stdout.on('data', (data) => {
        const lines = (rest + data).split('\n');
        rest = lines.pop();
        lines.forEach(read);
    });
    return child;
}

/**
 * Samples the most memory each service's programs held, without the file cache, and the largest use
 * of the scratch space.
 */
function watch() {
    const most = { memory: {}, scratch: 0 };
    const children = SERVICES.map((service) =>
        follow(
            service,
            // The first name is that of cgroup version 2, the second of version 1.
            "while :; do grep -shE '^(anon|total_rss) ' /sys/fs/cgroup/memory.stat /sys/fs/cgroup/memory/memory.stat; sleep 0.2; done",
            (line) => (most.memory[service] = Math.max(most.memory[service] ?? 0, Number(line.split(' ')[1]))),
        ),
    );
    children.push(
        follow(
            'convert-worker',
            'while :; do du -sk /scratch 2>/dev/null | cut -f1; sleep 0.2; done',
            (line) => (most.scratch = Math.max(most.scratch, Number(line) * 1024)),
        ),
    );
    return { most, stop: () => children.forEach((child) => child.stdin.end()) };
}

/** The kernel's own record since the service started. It counts the file cache too. */
const peak = (service) =>
    Number(
        compose(
            'exec', '-T', service, 'sh', '-c',
            'cat /sys/fs/cgroup/memory.peak 2>/dev/null || cat /sys/fs/cgroup/memory/memory.max_usage_in_bytes',
        ),
    );

async function checksum(path) {
    const hash = createHash('sha256');
    for await (const chunk of createReadStream(path)) hash.update(chunk);
    return hash.digest('hex');
}

/** Sends the file, stops at half and continues, as when a person chooses the same file again. */
async function upload(datasetId, file) {
    const start = performance.now();
    const { versionId, partSize } = await startUpload(datasetId, file, limit);
    const stop = new AbortController();
    let sentAtStop = 0;
    // Half the file, or with only two parts whichever arrives first.
    const half = Math.min(file.size / 2, file.size - partSize);
    await assert.rejects(
        uploadFile(file, versionId, partSize, {
            signal: stop.signal,
            onProgress: (bytes) => {
                if (bytes > 0 && bytes >= half && !stop.signal.aborted) {
                    sentAtStop = bytes;
                    stop.abort();
                }
            },
        }),
    );
    const first = seconds(start);
    const again = performance.now();
    let resumedAt;
    await uploadFile(file, versionId, partSize, { onProgress: (bytes) => (resumedAt ??= bytes) });
    assert.ok(resumedAt > 0 && resumedAt < file.size, `the upload resumed at byte ${resumedAt}`);
    return { versionId, first, rest: seconds(again), sentAtStop, resumedAt };
}

async function convert(versionId) {
    const start = performance.now();
    for (;;) {
        const [status, reason] = sql(
            `SELECT status, failure_reason FROM dataset_versions WHERE id = '${versionId}'`,
        ).split('|');
        if (status === 'ready') return seconds(start);
        assert.equal(status, 'converting', reason);
        assert.ok(seconds(start) < 3600, 'no result after an hour');
        await sleep(1000);
    }
}

/** Asks for tiles anywhere the file has something, at any of its zoom levels. */
async function tiles(versionId, kind) {
    const meta = JSON.parse(sql(`SELECT meta FROM dataset_versions WHERE id = '${versionId}'`));
    const [west, south, east, north] = meta.bounds;
    // Always the same places, so that two runs can be compared.
    let state = 1;
    const random = () => (state = (state * 48271) % 2147483647) / 2147483647;
    const column = (longitude, size) => Math.floor(((longitude + 180) / 360) * size);
    const row = (latitude, size) => {
        const angle = (latitude * Math.PI) / 180;
        return Math.floor(((1 - Math.asinh(Math.tan(angle)) / Math.PI) / 2) * size);
    };
    const between = (first, last) => first + Math.floor(random() * (last - first + 1));
    const wanted = Array.from({ length: TILES }, () => {
        const z = between(meta.minzoom, meta.maxzoom);
        const size = 2 ** z;
        const x = between(column(west, size), Math.min(column(east, size), size - 1));
        const y = between(row(north, size), Math.min(row(south, size), size - 1));
        return `/versions/${versionId}/${kind}/${z}/${x}/${y}`;
    });

    const times = [];
    const statuses = {};
    let bytes = 0;
    await Promise.all(
        Array.from({ length: TILES_AT_ONCE }, async () => {
            for (let url = wanted.pop(); url; url = wanted.pop()) {
                const start = performance.now();
                const response = await fetch(url);
                const body = await response.arrayBuffer();
                // `fetch` unpacks a compressed tile, so its own length is not what was sent.
                bytes = Math.max(bytes, Number(response.headers.get('content-length') ?? body.byteLength));
                times.push(performance.now() - start);
                statuses[response.status] = (statuses[response.status] ?? 0) + 1;
            }
        }),
    );
    assert.ok(Object.keys(statuses).every((status) => status === '200' || status === '204'), JSON.stringify(statuses));
    times.sort((a, b) => a - b);
    const at = (share) => times[Math.ceil(times.length * share) - 1];
    return { median: at(0.5), p95: at(0.95), slowest: at(1), statuses, largest: bytes };
}

/** Takes half of the original, drops the connection, and asks for the rest as a browser would. */
async function download(versionId, size) {
    const url = `/versions/${versionId}/download`;
    const hash = createHash('sha256');
    const start = performance.now();
    let received = 0;
    const stop = new AbortController();
    const first = await fetch(url, { signal: stop.signal });
    assert.equal(first.status, 200);
    for await (const chunk of first.body) {
        hash.update(chunk);
        received += chunk.length;
        if (received >= size / 2) break;
    }
    stop.abort();
    const stoppedAt = received;
    const rest = await fetch(url, {
        headers: { range: `bytes=${stoppedAt}-`, 'if-range': first.headers.get('etag') },
    });
    assert.equal(rest.status, 206);
    for await (const chunk of rest.body) {
        hash.update(chunk);
        received += chunk.length;
    }
    assert.equal(received, size);
    return { time: seconds(start), stoppedAt, checksum: hash.digest('hex') };
}

async function run(name, kind) {
    const path = `${folder}/${name}`;
    const file = await openAsBlob(path);
    file.name = name;
    const sum = await checksum(path);

    compose('restart', ...SERVICES);
    compose('up', '-d', '--wait');
    // Drops a connection that was open before the restart.
    await fetch('/up').catch(() => {});
    const watched = watch();
    const dataset = await post('/datasets', { title: `Large ${kind}`, licence: 'CC0-1.0' });
    const sent = await upload(dataset.split('/').pop(), file);
    const converted = await convert(sent.versionId);
    const drawn = await tiles(sent.versionId, kind);
    const got = await download(sent.versionId, file.size);
    watched.stop();
    assert.equal(got.checksum, sum, 'the download differs from the file');

    const derived = Number(sql(`SELECT convert_bytes FROM dataset_versions WHERE id = '${sent.versionId}'`));
    const memory = Object.fromEntries(
        SERVICES.map((service) => [service, { own: watched.most.memory[service], peak: peak(service) }]),
    );
    console.log(`\n${name}: ${MB(file.size)} (${file.size} bytes)`);
    console.log(`  upload: stopped after ${sent.first.toFixed(1)} s with ${MB(sent.sentAtStop)} stored,`,
        `resumed at ${MB(sent.resumedAt)} and took ${sent.rest.toFixed(1)} s more`);
    console.log(`  conversion: ${converted.toFixed(0)} s, reserved ${MB(derived)} beyond the original,`,
        `most scratch space used ${MB(watched.most.scratch)}`);
    console.log(`  tiles: ${TILES} requests, ${TILES_AT_ONCE} at once: median ${drawn.median.toFixed(0)} ms,`,
        `95% within ${drawn.p95.toFixed(0)} ms, slowest ${drawn.slowest.toFixed(0)} ms,`,
        `largest ${Math.round(drawn.largest / 1024)} KiB, ${JSON.stringify(drawn.statuses)}`);
    console.log(`  download: ${got.time.toFixed(1)} s, stopped at ${MB(got.stoppedAt)}; checksum equal`);
    for (const [service, { own, peak }] of Object.entries(memory)) {
        console.log(`  memory, ${service}: ${MiB(own)} held by programs, ${MiB(peak)} with file cache`);
    }

    const failures = [];
    // With the file cache, which the kernel can take back, so this is the stricter of the two.
    if (memory.app.peak >= 500e6) failures.push(`${name}: the app used ${MB(memory.app.peak)} of memory`);
    if (drawn.p95 > 1000) failures.push(`${name}: 95% of tiles took up to ${drawn.p95.toFixed(0)} ms`);
    return failures;
}

await signUp();
const failures = [...(await run('raster.tif', 'raster')), ...(await run('vector.gpkg', 'vector'))];
console.log(failures.length ? `\nFAIL\n${failures.join('\n')}` : '\nPASS');
process.exit(failures.length ? 1 : 0);
