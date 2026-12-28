import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { discardUpload, startUpload, uploadFile, UploadStopped } from './uploader';

const PART = 4;
const LIMIT = { max_bytes: 20, max_size: '20 bytes' };

type Answer = Response | Error | Promise<Response>;

let calls: { method: string; url: string; body: BodyInit | null | undefined; headers: Headers }[];
let answer: (method: string, url: string) => Answer | undefined;

const file = (size: number) => new File([new Uint8Array(size).map((_, index) => index)], 'map.tif');
const done = () => new Response(null, { status: 204 });
const fails = (status: number, message = '') => Response.json({ message }, { status });
const sent = (method: string) => calls.filter((call) => call.method === method).map((call) => call.url);
const parts = (...numbers: number[]) => Response.json(numbers.map((number) => ({ number, size: PART })));

beforeEach(() => {
    vi.useFakeTimers();
    calls = [];
    answer = () => undefined;
    vi.stubGlobal('document', { cookie: 'theme=dark; XSRF-TOKEN=a%3Db' });
    vi.stubGlobal('fetch', async (url: string, init: RequestInit = {}) => {
        const method = init.method ?? 'GET';
        calls.push({ method, url, body: init.body, headers: new Headers(init.headers) });
        const result = await (answer(method, url) ?? (method === 'GET' ? parts() : done()));
        if (result instanceof Error) {
            throw result;
        }
        return result;
    });
});

afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

/** What stopped an upload, with every wait skipped. */
async function stopped(upload: Promise<unknown>): Promise<UploadStopped> {
    const error = upload.then(
        () => new Error('the upload went through'),
        (reason: unknown) => reason,
    );
    await vi.runAllTimersAsync();
    const reason = await error;
    if (!(reason instanceof UploadStopped)) {
        throw reason;
    }
    return reason;
}

test('a file above the limit is refused before anything is sent', async () => {
    const error = await stopped(startUpload('d1', file(21), LIMIT));

    expect(error.reason).toBe('refused');
    expect(error.message).toBe('Files can be at most 20 bytes');
    expect(calls).toEqual([]);
});

test('a file is announced with its name and size', async () => {
    answer = () => Response.json({ version_id: 'v1', part_size: PART });

    expect(await startUpload('d1', file(20), LIMIT)).toEqual({ versionId: 'v1', partSize: PART });
    expect(sent('POST')).toEqual(['/datasets/d1/versions']);
    expect(calls[0].body).toBe('{"name":"map.tif","size":20}');
    expect(calls[0].headers.get('x-xsrf-token')).toBe('a=b');
});

test('a corrected file is announced with what has changed', async () => {
    answer = () => Response.json({ version_id: 'v2', part_size: PART });

    await startUpload('d1', file(20), LIMIT, 'One more winter');
    expect(calls[0].body).toBe('{"name":"map.tif","size":20,"change_note":"One more winter"}');
});

test('the reason for a refusal comes from the server', async () => {
    answer = () =>
        Response.json(
            {
                message: 'Invalid',
                errors: { name: ['Upload a GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file'] },
            },
            { status: 422 },
        );

    const error = await stopped(startUpload('d1', file(5), LIMIT));
    expect([error.reason, error.message]).toEqual([
        'refused',
        'Upload a GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file',
    ]);
});

test('every part is sent with the CSRF token, then the upload is completed', async () => {
    const progress: number[] = [];
    await uploadFile(file(10), 'v1', PART, { onProgress: (bytes) => progress.push(bytes) });

    expect(sent('PUT')).toEqual(['/versions/v1/parts/1', '/versions/v1/parts/2', '/versions/v1/parts/3']);
    const last = calls.find((call) => call.url.endsWith('/parts/3'))?.body as Blob;
    expect([...new Uint8Array(await last.arrayBuffer())]).toEqual([8, 9]);
    expect(calls.at(-1)?.url).toBe('/versions/v1/complete');
    for (const call of calls.filter((call) => call.method !== 'GET')) {
        expect(call.headers.get('x-xsrf-token')).toBe('a=b');
    }
    expect(progress).toEqual([0, 4, 8, 10]);
});

test('parts that have arrived are not sent again, unless their size is wrong', async () => {
    answer = (method) => (method === 'GET' ? parts(1, 2) : undefined);
    await uploadFile(file(14), 'v1', PART);
    expect(sent('PUT')).toEqual(['/versions/v1/parts/3', '/versions/v1/parts/4']);

    calls = [];
    await uploadFile(file(7), 'v1', PART);
    expect(sent('PUT')).toEqual(['/versions/v1/parts/2']);
});

test('three parts are sent at a time', async () => {
    const open: (() => void)[] = [];
    answer = (method) => (method === 'PUT' ? new Promise((resolve) => open.push(() => resolve(done()))) : undefined);
    const upload = uploadFile(file(20), 'v1', PART);

    await vi.advanceTimersByTimeAsync(0);
    expect(sent('PUT')).toHaveLength(3);
    open[1]();
    await vi.advanceTimersByTimeAsync(0);
    expect(sent('PUT')).toHaveLength(4);
    open[0]();
    open[2]();
    open[3]();
    await vi.advanceTimersByTimeAsync(0);
    open[4]();
    await upload;
});

test('a failed part is sent again after 1, 2, 4, 8 and 16 seconds, then the upload can be continued', async () => {
    const times: number[] = [];
    const start = Date.now();
    answer = (method) => {
        if (method !== 'PUT') return undefined;
        times.push((Date.now() - start) / 1000);
        return times.length % 2 ? new TypeError('Failed to fetch') : fails(503);
    };

    const error = await stopped(uploadFile(file(3), 'v1', PART));

    expect(times).toEqual([0, 1, 3, 7, 15, 31]);
    expect(error.reason).toBe('interrupted');
    expect(sent('POST')).toEqual([]);

    answer = () => undefined;
    await uploadFile(file(3), 'v1', PART);
    expect(calls.at(-1)?.url).toBe('/versions/v1/complete');
});

test('when one part fails for good, the others stop', async () => {
    const signals: AbortSignal[] = [];
    const stub = globalThis.fetch;
    vi.stubGlobal('fetch', (url: string, init: RequestInit = {}) => {
        if (init.signal) signals.push(init.signal);
        if (url.endsWith('/parts/2')) {
            return new Promise((_, reject) => {
                init.signal?.addEventListener('abort', () => reject(new DOMException('Aborted', 'AbortError')));
            });
        }
        return stub(url, init);
    });
    answer = (method) => (method === 'GET' ? undefined : fails(409, 'This upload has ended. Start it again.'));

    const error = await stopped(uploadFile(file(20), 'v1', PART));

    expect([error.reason, error.message]).toEqual(['ended', 'This upload has ended. Start it again.']);
    expect(signals.every((signal) => signal.aborted)).toBe(true);
});

test.each([403, 404])('a %i after the session has ended asks to sign in, then the upload continues', async (status) => {
    let signedIn = false;
    // A guest is sent to the sign-in page, which `fetch` reports like this.
    const redirect = { type: 'opaqueredirect', ok: false, status: 0 } as Response;
    answer = (method, url) => {
        if (signedIn) return url.endsWith('/parts') ? parts(1) : undefined;
        if (url === '/datasets') return redirect;
        return url.endsWith('/parts') ? parts() : fails(status);
    };

    const error = await stopped(uploadFile(file(6), 'v1', PART));
    expect(error.reason).toBe('signed-out');

    signedIn = true;
    calls = [];
    await uploadFile(file(6), 'v1', PART);
    expect(sent('PUT')).toEqual(['/versions/v1/parts/2']);
});

test('an upload that no longer exists has ended', async () => {
    answer = (_, url) => (url === '/datasets' ? new Response('') : fails(404));

    expect((await stopped(uploadFile(file(3), 'v1', PART))).reason).toBe('ended');
});

test('a lost connection is not taken for an upload that has ended', async () => {
    answer = (_, url) => (url === '/datasets' ? new TypeError('Failed to fetch') : fails(404));

    expect((await stopped(uploadFile(file(3), 'v1', PART))).reason).toBe('interrupted');
});

test('a file that another tab has finished counts as uploaded', async () => {
    answer = (method) => (method === 'PUT' ? fails(409, 'This upload has already finished.') : undefined);

    await uploadFile(file(20), 'v1', PART);
    expect(calls.at(-1)?.url).toBe('/versions/v1/complete');
});

test('an answer that breaks off counts as a lost connection', async () => {
    const broken = () => new Response('<html>');
    answer = broken;
    expect((await stopped(startUpload('d1', file(5), LIMIT))).reason).toBe('interrupted');

    answer = (method) => (method === 'GET' && calls.length < 3 ? broken() : undefined);
    calls = [];
    const upload = uploadFile(file(3), 'v1', PART);
    await vi.runAllTimersAsync();
    await upload;
    expect(sent('GET')).toHaveLength(3);
});

test('an upload can be stopped from outside', async () => {
    const stop = new AbortController();
    answer = (method) => (method === 'PUT' ? fails(503) : undefined);
    const upload = uploadFile(file(3), 'v1', PART, { signal: stop.signal }).catch((error: unknown) => error);
    await vi.advanceTimersByTimeAsync(1500);
    stop.abort();
    await vi.runAllTimersAsync();

    expect(await upload).toBeInstanceOf(Error);
    expect(sent('PUT')).toHaveLength(2);
    expect(sent('POST')).toEqual([]);
});

test('a token that changed is read again', async () => {
    answer = (method) => {
        if (method !== 'PUT' || sent('PUT').length > 1) return undefined;
        vi.stubGlobal('document', { cookie: 'XSRF-TOKEN=new' });
        return fails(403);
    };

    const upload = uploadFile(file(3), 'v1', PART);
    await vi.runAllTimersAsync();
    await upload;
    expect(calls.at(-1)?.headers.get('x-xsrf-token')).toBe('new');
});

test('discarding an upload that has ended already is no error', async () => {
    for (const status of [204, 404, 409]) {
        answer = (method) => (method === 'DELETE' && status !== 204 ? fails(status) : undefined);
        await discardUpload('v1');
    }
    expect(sent('DELETE')).toEqual(Array(3).fill('/versions/v1/upload'));

    answer = (method) => (method === 'DELETE' ? fails(503) : undefined);
    expect((await stopped(discardUpload('v1'))).reason).toBe('interrupted');
});
