import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { forget, recall, remember } from './remembered-upload';

const upload = { versionId: 'v1', partSize: 4 };
const file = (name = 'map.tif', content = 'hello', lastModified = 1) => new File([content], name, { lastModified });

beforeEach(() => {
    const items = new Map<string, string>();
    vi.stubGlobal('localStorage', {
        getItem: (key: string) => items.get(key) ?? null,
        setItem: (key: string, value: string) => items.set(key, value),
        removeItem: (key: string) => items.delete(key),
    });
});

afterEach(() => void vi.unstubAllGlobals());

test('the same file continues its upload until it is forgotten', () => {
    remember('d1', file(), upload);

    expect(recall('d1', file())).toEqual(upload);
    expect(recall('d2', file())).toBeNull();
    forget('d1');
    expect(recall('d1', file())).toBeNull();
});

test('another or a changed file starts anew', () => {
    remember('d1', file(), upload);

    for (const other of [file('other.tif'), file('map.tif', 'hello!'), file('map.tif', 'hallo', 2)]) {
        expect(recall('d1', other)).toBeNull();
    }
});

test('a browser without storage does not fail', () => {
    vi.stubGlobal('localStorage', undefined);

    remember('d1', file(), upload);
    expect(recall('d1', file())).toBeNull();
    forget('d1');
});
