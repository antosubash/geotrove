// The large-file run of run.sh: upload, convert, tiles and download, with interruptions.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createReadStream, openAsBlob } from 'node:fs';
import { setTimeout as sleep } from 'node:timers/promises';

// The pages' own uploader, so that the run sends and resumes a file as a browser does.
import { startUpload, uploadFile } from '../../../app/resources/js/lib/uploader.ts';
import { browser, compose, follow, MB, MiB, peak, randomTile, seeded, signUp, sql, watchMemory } from './system.mjs';

const folder = process.argv[2];
// The server holds the limit; it refuses a file that is too large.
const limit = { max_bytes: Infinity, max_size: 'the limit' };
const SERVICES = ['app', 'worker', 'convert-worker', 'convert', 'db', 'storage'];
const TILES = 200;
const TILES_AT_ONCE = 6; // as many as a browser asks one server for

const seconds = (since) => (performance.now() - since) / 1000;

// The uploader finds these where a browser has them.
const me = browser();
globalThis.fetch = me.fetch;
globalThis.document = me.document;

/** The memory of each service, and the largest use of the scratch space. */
function watch() {
    const memory = watchMemory(SERVICES);
    const most = { memory: memory.most, scratch: 0 };
    const du = follow(
        'convert-worker',
        'while :; do du -sk /scratch 2>/dev/null | cut -f1; sleep 0.2; done',
        (line) => (most.scratch = Math.max(most.scratch, Number(line) * 1024)),
    );
    return {
        most,
        stop: () => {
            memory.stop();
            du.stdin.end();
        },
    };
}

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
    // Always the same places, so that two runs can be compared.
    const random = seeded(1);
    const wanted = Array.from({ length: TILES }, () => randomTile(versionId, kind, meta, random));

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
    const dataset = await me.send('POST', '/datasets', { title: `Large ${kind}`, licence: 'CC0-1.0' });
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

await signUp(me, 'Large run');
const failures = [...(await run('raster.tif', 'raster')), ...(await run('vector.gpkg', 'vector'))];
console.log(failures.length ? `\nFAIL\n${failures.join('\n')}` : '\nPASS');
process.exit(failures.length ? 1 : 0);
