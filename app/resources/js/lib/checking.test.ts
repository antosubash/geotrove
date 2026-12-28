import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { after, type CheckedPhoto, countsNow, decide, groupOf, NotStored } from '@/lib/checking';

const photo: CheckedPhoto = {
    id: 'a',
    name: 'a.jpg',
    taken_at: null,
    state: 'cleaned',
    withheld: false,
    reported: false,
    run: 'r',
    unsure: [],
};

afterEach(() => vi.unstubAllGlobals());

describe('decisions', () => {
    it('put a photo into one group', () => {
        expect(groupOf(photo)).toBe('open');
        expect(groupOf(after(photo, 'check'))).toBe('checked');
        const withheld = after(after(photo, 'check'), 'withhold');
        expect(groupOf(withheld)).toBe('withheld');
        expect(groupOf(after(withheld, 'show again'))).toBe('checked');
    });

    it('change the numbers of the server', () => {
        const other = { ...photo, id: 'b' };
        const third = { ...photo, id: 'c' };
        const last = { ...photo, id: 'd' };
        const now = [
            after(photo, 'check'),
            after(other, 'withhold'),
            after(third, [[0, 0, 1, 1]]),
            after(last, 'delete'),
        ];
        expect(countsNow({ open: 80, checked: 5, withheld: 0, waiting: 2 }, [photo, other, third, last], now)).toEqual({
            open: 76,
            checked: 6,
            withheld: 1,
            waiting: 3,
        });
    });
});

describe('decide', () => {
    const answer = (status: number) => {
        const fetch = vi.fn((_url: string, _init: RequestInit) => Promise.resolve(new Response(null, { status })));
        vi.stubGlobal('document', { cookie: 'XSRF-TOKEN=a%3D' });
        vi.stubGlobal('fetch', fetch);

        return fetch;
    };

    it('says which copy was looked at', async () => {
        const fetch = answer(204);
        await decide(photo, 'check');
        expect(fetch).toHaveBeenCalledWith('/images/a/check', {
            method: 'POST',
            body: '{"run":"r"}',
            headers: { accept: 'application/json', 'content-type': 'application/json', 'x-xsrf-token': 'a=' },
            keepalive: true,
        });
    });

    it('sends places to cover', async () => {
        const fetch = answer(204);
        await decide(photo, [[0.1, 0.2, 0.3, 0.4]]);
        expect(fetch.mock.calls[0]).toMatchObject([
            '/images/a/areas',
            { method: 'POST', body: '{"run":"r","areas":[[0.1,0.2,0.3,0.4]]}' },
        ]);
    });

    it('deletes the photo itself', async () => {
        const fetch = answer(204);
        await decide(photo, 'delete');
        expect(fetch.mock.calls[0]).toMatchObject(['/images/a', { method: 'DELETE' }]);
    });

    it('withholds and ends that', async () => {
        const fetch = answer(204);
        await decide(photo, 'withhold');
        await decide(photo, 'show again');
        expect(fetch.mock.calls.map(([url, init]) => [url, init.method])).toEqual([
            ['/images/a/withhold', 'POST'],
            ['/images/a/withhold', 'DELETE'],
        ]);
    });

    it.each([404, 409, 419, 422, 500])('fails when the server answers %i', async (status) => {
        answer(status);
        await expect(decide(photo, 'check')).rejects.toThrow(NotStored);
    });
});
