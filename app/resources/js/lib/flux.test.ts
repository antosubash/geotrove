import { expect, test } from 'vite-plus/test';

import allowed from './flux-files.json';

// Flux is being replaced by `components/ui` (#462). The list only ever gets shorter.
const sources = import.meta.glob<string>(['../**/*.{ts,tsx}', '!./flux.test.ts'], {
    query: '?raw',
    import: 'default',
    eager: true,
});
const using = Object.entries(sources)
    .filter(([, source]) => source.includes("from '@fluxui-dev/react"))
    .map(([path]) => (path.startsWith('./') ? `lib/${path.slice(2)}` : path.replace(/^\.\.\//, '')));

test('no file starts to use Flux', () => {
    expect(using.filter((file) => !allowed.includes(file))).toEqual([]);
});

test('a file that stopped using Flux leaves the list', () => {
    expect(allowed.filter((file) => !using.includes(file))).toEqual([]);
});
