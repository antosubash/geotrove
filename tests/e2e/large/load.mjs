// The load of load.sh: people who browse the catalog, look at maps and download, all at once.
import assert from 'node:assert/strict';
import { openAsBlob } from 'node:fs';
import { availableParallelism, cpus } from 'node:os';
import { setTimeout as sleep } from 'node:timers/promises';

// The pages' own uploader, so that the files arrive as a browser sends them.
import { startUpload, uploadFile } from '../../../app/resources/js/lib/uploader.ts';
import {
    browser, compose, follow, MB, MiB, peak, percentile, randomTile, seeded, signUp, sql, waitUntilReady, watchMemory,
} from './system.mjs';

const folder = process.argv[2];
const PEOPLE = (process.env.PEOPLE ?? '10,25,50,100,200,400,800').split(',').map(Number);
const STEP_SECONDS = Number(process.env.STEP_SECONDS ?? 60);
const CATALOG_SIZE = 2000;
const SIGNED_IN = 0.3; // the share of people with an account
const DOWNLOADS = 0.1; // the share of visits that end in a download
const SERVICES = ['app', 'db', 'storage'];
const WORDS = ['fields', 'heights', 'Europe', 'soil', 'forest'];
// Past these the system no longer serves people, so there is no point in more of them.
const TOO_MANY_ERRORS = 0.01;
const TOO_SLOW_MS = 5000;

/** Uploads a file as a new dataset, waits for its map and opens it to everyone. */
async function publish(owner, name, kind) {
    const file = await openAsBlob(`${folder}/${name}`);
    file.name = name;
    const title = `Load ${WORDS[kind === 'raster' ? 1 : 0]}`;
    const dataset = (await owner.send('POST', '/datasets', { title, licence: 'CC0-1.0' })).split('/').pop();
    const { versionId, partSize } = await startUpload(dataset, file, { max_bytes: Infinity });
    await uploadFile(file, versionId, partSize);
    await waitUntilReady(versionId);
    await owner.send('PATCH', `/datasets/${dataset}/project`, {
        project: null,
        agreed_access: 'public',
        versions: [versionId],
        confirmed: true,
    });
    const meta = JSON.parse(sql(`SELECT meta FROM dataset_versions WHERE id = '${versionId}'`));
    assert.equal((await browser().fetch(`/datasets/${dataset}`)).status, 200, 'a guest cannot open the dataset');
    return { dataset, version: versionId, kind, meta, size: file.size };
}

/** Copies the rows of the two datasets, so that the catalog has many to search. Only the two have files. */
function fillCatalog(real) {
    const words = `ARRAY[${WORDS.map((word) => `'${word}'`).join(', ')}]`;
    for (const { dataset, version } of real) {
        sql(`
            WITH copies AS (
                INSERT INTO datasets
                SELECT (jsonb_populate_record(d, jsonb_build_object(
                    'id', gen_random_uuid(),
                    'title', 'Copy ' || n || ' ' || (${words})[1 + n % ${WORDS.length}],
                    'created_at', d.created_at - n * interval '1 minute'))).*
                FROM datasets d, generate_series(1, ${CATALOG_SIZE / real.length}) n
                WHERE d.id = '${dataset}'
                RETURNING id
            )
            INSERT INTO dataset_versions
            SELECT (jsonb_populate_record(v, jsonb_build_object('id', gen_random_uuid(), 'dataset_id', copies.id))).*
            FROM copies, dataset_versions v
            WHERE v.id = '${version}'`);
    }
    sql('ANALYZE');
}

/** Accounts with the password of one that exists, as registering is limited, then each signs in. */
async function accounts(count, like) {
    sql(`
        INSERT INTO users
        SELECT (jsonb_populate_record(u, jsonb_build_object(
            'id', nextval('users_id_seq'), 'email', 'member-' || n || '-' || u.email))).*
        FROM users u, generate_series(1, ${count}) n
        WHERE u.email = '${like.email}'`);
    const signedIn = [];
    for (let n = 1; n <= count; n++) {
        const person = browser();
        await person.fetch('/login');
        const home = await person.send('POST', '/login', { email: `member-${n}-${like.email}`, password: like.password });
        assert.notEqual(home, '/login', 'a member could not sign in');
        signedIn.push(person);
    }
    return signedIn;
}

/** One request, read to its end. `kind` is the line of the report that it counts to. */
async function ask(record, person, kind, url) {
    const start = performance.now();
    try {
        const response = await person.fetch(url, { signal: AbortSignal.timeout(60_000) });
        let bytes = 0;
        for await (const chunk of response.body ?? []) bytes += chunk.length;
        record(kind, performance.now() - start, [200, 204].includes(response.status) ? null : response.status, bytes);
    } catch (error) {
        record(kind, performance.now() - start, error.cause?.code ?? error.name, 0);
    }
}

/** A map view: the tiles in view, as many at once as a browser asks one server for. */
async function lookAtMap(record, person, shown, random) {
    const wanted = Array.from({ length: 12 }, () => randomTile(shown.version, shown.kind, shown.meta, random));
    await Promise.all(
        Array.from({ length: 6 }, async () => {
            for (let url = wanted.pop(); url; url = wanted.pop()) await ask(record, person, `${shown.kind} tile`, url);
        }),
    );
}

/** What one person does until the step is over: find a dataset, look at its map, now and then take it. */
async function visit(record, person, real, random, until) {
    const think = () => sleep(1000 + random() * 4000);
    const pick = (list) => list[Math.floor(random() * list.length)];
    // People do not all arrive in the same moment.
    await sleep(random() * 5000);
    while (Date.now() < until) {
        const search = random() < 0.5 ? `?q=${pick(WORDS)}` : '';
        await ask(record, person, 'catalog', `/catalog${search}`);
        await ask(record, person, 'outlines', `/catalog/outlines${search}`);
        await think();
        const shown = pick(real);
        await ask(record, person, 'dataset page', `/datasets/${shown.dataset}`);
        await lookAtMap(record, person, shown, random);
        await think();
        await lookAtMap(record, person, shown, random);
        if (random() < DOWNLOADS) await ask(record, person, 'download', `/versions/${shown.version}/download`);
        await think();
    }
}

/** Seconds of processor time that a service has used since it started. */
function processorSeconds(service) {
    const [value, unit] = compose(
        'exec', '-T', service, 'sh', '-c',
        // cgroup version 2 counts microseconds, version 1 nanoseconds.
        "awk '/^usage_usec/ {print $2, 1e6}' /sys/fs/cgroup/cpu.stat 2>/dev/null || " +
            'echo "$(cat /sys/fs/cgroup/cpuacct/cpuacct.usage) 1000000000"',
    ).split(' ').map(Number);
    return value / unit;
}

/** Busy and all time of every core, in milliseconds. */
function machine() {
    return cpus().reduce(
        ([busy, all], { times }) => {
            const total = times.user + times.nice + times.sys + times.idle + times.irq;
            return [busy + total - times.idle, all + total];
        },
        [0, 0],
    );
}

async function step(people, members, real) {
    const times = {};
    const errors = {};
    let requests = 0;
    let inTime = 0;
    let received = 0;
    let until = Infinity;
    const record = (kind, ms, error, bytes) => {
        requests++;
        // The rates are of the step itself: afterwards ever fewer people finish their visits.
        if (Date.now() <= until) {
            inTime++;
            received += bytes;
        }
        (times[kind] ??= []).push(ms);
        if (error !== null) errors[`${kind} ${error}`] = (errors[`${kind} ${error}`] ?? 0) + 1;
    };

    const memory = watchMemory(SERVICES);
    const connections = [];
    const counting = follow(
        'db',
        'while :; do psql -U geotrove -tAc "SELECT count(*) FROM pg_stat_activity WHERE datname = \'geotrove\'"; sleep 1; done',
        // One of them is the one that counts.
        (line) => connections.push(Number(line) - 1),
    );
    const before = SERVICES.map(processorSeconds);
    const [busy, all] = machine();
    const own = process.cpuUsage();
    const start = Date.now();
    until = start + STEP_SECONDS * 1000;
    // Read when the step ends, while everyone is still at it.
    const atEnd = sleep(STEP_SECONDS * 1000).then(() => ({
        machine: machine(),
        used: process.cpuUsage(own),
        cores: Object.fromEntries(
            SERVICES.map((service, i) => [
                service,
                (processorSeconds(service) - before[i]) / ((Date.now() - start) / 1000),
            ]),
        ),
    }));
    await Promise.all(
        Array.from({ length: people }, (_, n) => {
            // Far apart, or everyone would draw nearly the same first numbers and arrive together.
            const random = seeded(((n + 1) * 1_000_003) % 2147483647);
            const signedIn = n < people * SIGNED_IN;
            // Each guest at an address of their own, as most are.
            const person = signedIn ? members[n % members.length] : browser(`10.${PEOPLE.indexOf(people)}.${n >> 8}.${n % 256}`);
            return visit(record, person, real, random, until);
        }),
    );
    const seconds = (Date.now() - start) / 1000;
    const {
        machine: [busyAfter, allAfter],
        used,
        cores,
    } = await atEnd;
    memory.stop();
    counting.stdin.end();

    const report = {};
    for (const [kind, list] of Object.entries(times)) {
        list.sort((a, b) => a - b);
        const at = (share) => Math.round(percentile(list, share));
        report[kind] = { requests: list.length, median: at(0.5), p95: at(0.95), p99: at(0.99), slowest: at(1) };
    }
    const failed = Object.values(errors).reduce((sum, count) => sum + count, 0);

    console.log(`\n${people} people, ${seconds.toFixed(0)} s: ${(inTime / STEP_SECONDS).toFixed(0)} requests/s,`,
        `${MB(received / STEP_SECONDS)}/s received, ${failed} of ${requests} failed ${JSON.stringify(errors)}`);
    console.table(report);
    console.log(
        `  processor: ${((100 * (busyAfter - busy)) / (allAfter - all)).toFixed(0)}% of ${availableParallelism()} cores busy;`,
        SERVICES.map((service) => `${service} ${cores[service].toFixed(1)}`).join(', ') + ',',
        `the load itself ${((used.user + used.system) / 1e6 / STEP_SECONDS).toFixed(1)} cores`,
    );
    console.log(
        `  memory held by programs: ${SERVICES.map((service) => `${service} ${MiB(memory.most[service])}`).join(', ')};`,
        `database connections at most ${Math.max(...connections)}`,
    );

    const pageP95 = Math.max(...['catalog', 'dataset page'].map((kind) => report[kind]?.p95 ?? 0));
    return failed / requests > TOO_MANY_ERRORS || pageP95 > TOO_SLOW_MS;
}

// Without this every guest has the address of this machine, and shares one allowance for tiles and downloads.
assert.equal(compose('exec', '-T', 'app', 'printenv', 'TRUSTED_PROXIES'), '*', 'start the system with TRUSTED_PROXIES=*');

const owner = browser();
const account = await signUp(owner, 'Load owner');
const asBrowser = { fetch: globalThis.fetch, document: globalThis.document };
Object.assign(globalThis, { fetch: owner.fetch, document: owner.document });
const real = [await publish(owner, 'raster.tif', 'raster'), await publish(owner, 'vector.gpkg', 'vector')];
Object.assign(globalThis, asBrowser);
fillCatalog(real);
const members = await accounts(Math.ceil(Math.max(...PEOPLE) * SIGNED_IN), account);
console.log(`${sql("SELECT count(*) FROM datasets WHERE agreed_access = 'public'")} public datasets, ${members.length} accounts, downloads of`,
    real.map(({ size }) => MB(size)).join(' and '));

compose('restart', 'app', 'db', 'storage');
compose('up', '-d', '--wait');
for (const people of PEOPLE) {
    if (await step(people, members, real)) {
        console.log(`\nStopped: more than ${TOO_MANY_ERRORS * 100}% failed, or 95% of pages took over ${TOO_SLOW_MS} ms.`);
        break;
    }
    await sleep(5000);
}
for (const service of SERVICES) console.log(`most memory with file cache, ${service}: ${MiB(peak(service))}`);
