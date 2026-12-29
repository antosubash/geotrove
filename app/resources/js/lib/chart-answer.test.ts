import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { answerTo } from './chart-answer';

const answer = { fitting: 2, group_count: 1, groups: [{ values: [], rows: 2, summaries: [] }] };
const reply = (status: number, body: unknown = {}) => Response.json(body, { status });
const chart = { id: 'c', version_id: 'v', question: { layer: 1 } };

function server(...replies: (Response | Error)[]) {
    const fetch = vi.fn(async (_url: string, _request: RequestInit) => {
        const next = replies.shift()!;
        if (next instanceof Error) throw next;

        return next;
    });
    vi.stubGlobal('fetch', fetch);

    return fetch;
}

const ask = (readAt?: string) => answerTo(chart, readAt, new AbortController().signal);

/** Lets all waiting between two tries pass at once. */
async function hurried<T>(asked: Promise<T>): Promise<T> {
    await vi.runAllTimersAsync();

    return asked;
}

afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
});

describe('the answer of a chart', () => {
    it('is read by its id where the chart is published', async () => {
        const fetch = server(reply(200, answer));

        expect(await ask('/presentations/p')).toEqual({ answer });
        expect(fetch.mock.calls[0]![0]).toBe('/presentations/p/charts/c');
        expect(fetch.mock.calls[0]![1].method).toBeUndefined();
    });

    it('comes from the file while its author tries it', async () => {
        vi.stubGlobal('document', { cookie: 'XSRF-TOKEN=secret%3D' });
        const fetch = server(reply(200, answer));

        expect(await ask()).toEqual({ answer });
        const [url, request] = fetch.mock.calls[0]!;
        expect(url).toBe('/versions/v/summary');
        expect(request).toMatchObject({ method: 'POST', body: '{"layer":1}' });
        expect(new Headers(request.headers).get('X-XSRF-TOKEN')).toBe('secret=');
    });

    it('is asked for again while the server is busy', async () => {
        vi.useFakeTimers();
        const fetch = server(reply(429), reply(429), reply(200, answer));

        expect(await hurried(ask('/presentations/p'))).toEqual({ answer });
        expect(fetch).toHaveBeenCalledTimes(3);
    });

    it('says in the end that the server is busy', async () => {
        vi.useFakeTimers();
        const fetch = server(...Array.from({ length: 9 }, () => reply(429, { message: 'Busy.' })));

        expect(await hurried(ask('/presentations/p'))).toEqual({ failure: 'Busy.' });
        expect(fetch.mock.calls.length).toBeLessThan(9);
    });

    it('is not asked for again while an author tries it, as each try counts', async () => {
        vi.stubGlobal('document', { cookie: '' });
        const fetch = server(reply(429, { message: 'Too many.' }));

        expect(await ask()).toEqual({ failure: 'Too many.' });
        expect(fetch).toHaveBeenCalledOnce();
    });

    it('says why the question cannot be answered', async () => {
        server(reply(422, { message: 'Take larger steps.' }));

        expect(await ask('/presentations/p')).toEqual({ failure: 'Take larger steps.' });
    });

    it('says something of its own for all other failures', async () => {
        for (const failed of [reply(500, { message: 'Server Error' }), reply(404), new TypeError('no network')]) {
            server(failed);

            expect(await ask('/presentations/p')).toEqual({
                failure: 'This chart cannot be loaded now. Try again later.',
            });
        }
    });

    it('leads to two-step sign-in', async () => {
        server(reply(403));

        expect(await ask('/presentations/p')).toEqual({ failure: 'two-step' });
    });
});
