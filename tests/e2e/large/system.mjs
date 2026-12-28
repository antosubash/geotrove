// What the runs of run.sh and load.sh share: the running system and a browser's side of it.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';

export const base = process.env.APP_URL ?? 'http://localhost:8000';
export const compose = (...args) => execFileSync('docker', ['compose', ...args], { encoding: 'utf8' }).trim();
export const sql = (query) => compose('exec', '-T', 'db', 'psql', '-U', 'geotrove', '-qtAc', query);
export const geotrove = (...args) => compose('exec', '-T', 'app', 'geotrove', ...args);
export const MiB = (bytes) => `${Math.round(bytes / 2 ** 20)} MiB`;
export const MB = (bytes) => `${Math.round(bytes / 1e6)} MB`;

const plainFetch = globalThis.fetch;

/**
 * One person's browser: cookies and base address, which `fetch` in Node has not. `address` is where the person
 * seems to be, which the system believes only with TRUSTED_PROXIES=*.
 */
export function browser(address) {
    const cookies = new Map();
    const document = {
        get cookie() {
            return [...cookies].map(([name, value]) => `${name}=${value}`).join('; ');
        },
    };
    const fetch = async (url, init = {}) => {
        const headers = new Headers(init.headers);
        headers.set('cookie', document.cookie);
        if (address) headers.set('x-forwarded-for', address);
        const response = await plainFetch(new URL(url, base), { redirect: 'manual', ...init, headers });
        for (const cookie of response.headers.getSetCookie()) {
            const [pair] = cookie.split(';');
            cookies.set(pair.slice(0, pair.indexOf('=')), pair.slice(pair.indexOf('=') + 1));
        }
        return response;
    };
    /** Sends a form as the pages do, and returns where it leads. */
    const send = async (method, url, body) => {
        const token = decodeURIComponent(cookies.get('XSRF-TOKEN'));
        const response = await fetch(url, {
            method,
            headers: { 'content-type': 'application/json', accept: 'text/html', 'x-xsrf-token': token },
            body: JSON.stringify(body),
        });
        assert.ok([302, 303].includes(response.status), `${method} ${url}: ${response.status} ${await response.text()}`);
        return new URL(response.headers.get('location'), base).pathname;
    };
    return { document, fetch, send };
}

/** Creates a confirmed account and leaves the browser signed in to it. */
export async function signUp(person, name) {
    const email = `large-${randomBytes(6).toString('hex')}@example.org`;
    const password = randomBytes(24).toString('base64url');
    geotrove('settings:set', 'open_registration', 'true');
    await person.fetch('/register');
    await person.send('POST', '/register', { name, email, password, password_confirmation: password });
    geotrove('settings:reset', 'open_registration');
    // The run is not about email.
    sql(`UPDATE users SET email_verified_at = now() WHERE email = '${email}'`);
    return { email, password };
}

/** Runs a command in a service until its input is closed, and hands each line it prints to `read`. */
export function follow(service, command, read) {
    // Killing `exec` leaves the command running in the service, so it ends itself when its input closes. It waits
    // for what it killed: the database restarts when a process that it did not start ends by a signal.
    const child = spawn('docker', ['compose', 'exec', '-T', service, 'sh', '-c', `${command} & cat; kill $!; wait`]);
    let rest = '';
    child.stdout.on('data', (data) => {
        const lines = (rest + data).split('\n');
        rest = lines.pop();
        lines.forEach(read);
    });
    return child;
}

/** Samples the most memory each service's programs held, without the file cache. */
export function watchMemory(services) {
    const most = {};
    const children = services.map((service) =>
        follow(
            service,
            // The first name is that of cgroup version 2, the second of version 1.
            "while :; do grep -shE '^(anon|total_rss) ' /sys/fs/cgroup/memory.stat /sys/fs/cgroup/memory/memory.stat; sleep 0.2; done",
            (line) => (most[service] = Math.max(most[service] ?? 0, Number(line.split(' ')[1]))),
        ),
    );
    return { most, stop: () => children.forEach((child) => child.stdin.end()) };
}

/** The kernel's own record since the service started. It counts the file cache too. */
export const peak = (service) =>
    Number(
        compose(
            'exec', '-T', service, 'sh', '-c',
            'cat /sys/fs/cgroup/memory.peak 2>/dev/null || cat /sys/fs/cgroup/memory/memory.max_usage_in_bytes',
        ),
    );

/** Numbers from 0 to 1 that are the same on every run. */
export function seeded(seed) {
    let state = seed;
    return () => (state = (state * 48271) % 2147483647) / 2147483647;
}

/** The address of a tile anywhere the file has something, at any of its zoom levels. */
export function randomTile(versionId, kind, meta, random) {
    const [west, south, east, north] = meta.bounds;
    const column = (longitude, size) => Math.floor(((longitude + 180) / 360) * size);
    const row = (latitude, size) => {
        const angle = (latitude * Math.PI) / 180;
        return Math.floor(((1 - Math.asinh(Math.tan(angle)) / Math.PI) / 2) * size);
    };
    const between = (first, last) => first + Math.floor(random() * (last - first + 1));
    const z = between(meta.minzoom, meta.maxzoom);
    const size = 2 ** z;
    const x = between(column(west, size), Math.min(column(east, size), size - 1));
    const y = between(row(north, size), Math.min(row(south, size), size - 1));
    return `/versions/${versionId}/${kind}/${z}/${x}/${y}`;
}

/** Waits for the map of an upload. */
export async function waitUntilReady(versionId) {
    for (const started = Date.now(); ; await sleep(1000)) {
        const [status, reason] = sql(
            `SELECT status, failure_reason FROM dataset_versions WHERE id = '${versionId}'`,
        ).split('|');
        if (status === 'ready') return;
        assert.equal(status, 'converting', reason);
        assert.ok(Date.now() - started < 3600_000, 'no result after an hour');
    }
}

/** The value that `share` of the sorted list is at or below, such as 0.95. */
export const percentile = (sorted, share) => sorted[Math.ceil(sorted.length * share) - 1];
