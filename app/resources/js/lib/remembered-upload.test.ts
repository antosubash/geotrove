import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { forget, forgetVersion, recall, remember } from './remembered-upload';

let dataset = 0;
let id: string;

const upload = { versionId: 'v1', partSize: 4 };
const file = (name = 'map.tif', content = 'hello', lastModified = 1) => new File([content], name, { lastModified });

beforeEach(() => {
    id = `d${++dataset}`;
    const items = new Map<string, string>();
    vi.stubGlobal('localStorage', {
        getItem: (key: string) => items.get(key) ?? null,
        setItem: (key: string, value: string) => items.set(key, value),
        removeItem: (key: string) => items.delete(key),
    });
});

afterEach(() => void vi.unstubAllGlobals());

test('the same file continues its upload until it is forgotten', () => {
    remember(id, file(), upload);

    expect(recall(id, file())).toEqual(upload);
    expect(recall('other', file())).toBeNull();
    forget(id, file());
    expect(recall(id, file())).toBeNull();
});

test('another or a changed file starts anew', () => {
    remember(id, file(), upload);

    for (const other of [file('other.tif'), file('map.tif', 'hello!'), file('map.tif', 'hallo', 2)]) {
        expect(recall(id, other)).toBeNull();
    }
});

test('two files of one dataset keep their own uploads', () => {
    const other = file('other.tif');
    remember(id, file(), upload);
    remember(id, other, { versionId: 'v2', partSize: 4 });
    forget(id, other);

    expect(recall(id, other)).toBeNull();
    expect(recall(id, file())).toEqual(upload);
});

test('without storage, an upload continues while the page stays open', () => {
    vi.stubGlobal('localStorage', undefined);

    remember(id, file(), upload);
    expect(recall(id, file())).toEqual(upload);
    forget(id, file());
    expect(recall(id, file())).toBeNull();
});

test('a discarded upload is forgotten without its file', () => {
    // The browser gives the keys of its storage as properties.
    const storage = Object.create({
        getItem(this: Record<string, string>, key: string) {
            return this[key] ?? null;
        },
        setItem(this: Record<string, string>, key: string, value: string) {
            this[key] = value;
        },
        removeItem(this: Record<string, string>, key: string) {
            delete this[key];
        },
    }) as Storage;
    vi.stubGlobal('localStorage', storage);
    const other = file('other.tif');
    remember(id, file(), upload);
    remember(id, other, { versionId: 'v2', partSize: 4 });

    forgetVersion('v1');

    expect(recall(id, file())).toBeNull();
    expect(recall(id, other)).not.toBeNull();
});
