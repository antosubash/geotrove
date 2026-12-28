import { afterEach, expect, test, vi } from 'vite-plus/test';

import { copyText } from './copy';

afterEach(() => vi.unstubAllGlobals());

test('a text that reaches the clipboard is copied', async () => {
    const writeText = vi.fn(async () => {});
    vi.stubGlobal('navigator', { clipboard: { writeText } });

    expect(await copyText('secret')).toBe(true);
    expect(writeText).toHaveBeenCalledWith('secret');
});

test('without a clipboard nothing is said to be copied', async () => {
    vi.stubGlobal('navigator', {});

    expect(await copyText('secret')).toBe(false);
});

test('a browser that refuses has copied nothing', async () => {
    vi.stubGlobal('navigator', { clipboard: { writeText: () => Promise.reject(new Error('denied')) } });

    expect(await copyText('secret')).toBe(false);
});
