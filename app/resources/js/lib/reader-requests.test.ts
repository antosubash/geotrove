import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { photoAddress, readerRequest, requestAsGuest } from './reader-requests';

afterEach(() => vi.unstubAllGlobals());

describe('reader requests', () => {
    it('asks as a guest, without a cookie, once the page is in a frame', async () => {
        const asked = vi.fn(async () => new Response());
        vi.stubGlobal('fetch', asked);

        expect(photoAddress('a', 'small')).toBe('/images/a/small');
        requestAsGuest('de');
        await readerRequest('/presentations/p/charts/c', {});

        expect(asked).toHaveBeenCalledWith('/embed/presentations/p/charts/c?lang=de', { credentials: 'omit' });
        expect(photoAddress('a', 'small')).toBe('/public/images/a/small');
    });
});
