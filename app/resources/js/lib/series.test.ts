import { describe, expect, it } from 'vite-plus/test';

import type { MapVersion, Variable } from './dataset-map';
import { atFromSearch, latestOnly, mapAt, namedErrors, searchWith, seriesPayload, styleOf } from './series';

const variable = (name: string, level: string | null, times: (string | null)[]): Variable => ({
    name,
    level,
    title: name,
    unit: 'K',
    range: { min: times.length, max: 10 },
    times,
});
const sst = variable('sst', null, ['1980-01', '1980-02', '1980-03']);
const deep = variable('depth', '10 m', [null]);
const ramp = { type: 'ramp', min: 1, max: 2, ramp: 'grey' } as const;
const version = {
    range: { min: 0, max: 1 },
    style: { type: 'series', variables: [{ variable: 'depth', level: '10 m', style: ramp }] },
    series: [sst, deep],
} as unknown as MapVersion;

describe('a file with several maps', () => {
    it('reads the place from the address, and takes the first for what is not there', () => {
        const series = [sst, deep];
        expect(atFromSearch('?variable=0&step=2', series)).toEqual({ variable: 0, step: 2 });
        expect(atFromSearch('?variable=1&step=2', series)).toEqual({ variable: 1, step: 0 });
        expect(atFromSearch('?variable=7&step=-1', series)).toEqual({ variable: 0, step: 0 });
        expect(atFromSearch('?step=x', series)).toEqual({ variable: 0, step: 0 });
    });

    it('writes the place into an address, and keeps what else is there', () => {
        expect(searchWith('/datasets/a?tab=1#x', { variable: 1, step: 2 })).toBe(
            '/datasets/a?tab=1&variable=1&step=2#x',
        );
        expect(searchWith('/datasets/a?variable=1&step=2', { variable: 0, step: 0 })).toBe('/datasets/a');
    });

    it('gives each variable its own range and style', () => {
        const first = mapAt(version, { variable: 0, step: 1 });
        expect(first).toMatchObject({ at: { variable: 0, step: 1 }, range: sst.range, style: null });
        expect(mapAt(version, { variable: 1, step: 0 }).style).toEqual(ramp);
        // A file with one map stays as it is.
        const one = { ...version, series: null };
        expect(mapAt(one, { variable: 0, step: 0 })).toBe(one);
    });

    it('matches a style by name and level', () => {
        expect(styleOf(version.style, variable('depth', '20 m', [null]))).toBeNull();
        expect(styleOf(version.style, deep)).toEqual(ramp);
    });

    it('saves a new style for one variable beside those saved before', () => {
        const classes = { type: 'classes', classes: [] as never[] };
        expect(seriesPayload(version, new Map([[0, classes]]))).toEqual({
            type: 'series',
            variables: [
                { variable: 'sst', level: null, style: classes },
                { variable: 'depth', level: '10 m', style: ramp },
            ],
        });
    });
});

describe('a refused style', () => {
    it('names the variable of each problem that does not say it itself', () => {
        const sent = [
            { variable: 'sst', level: null },
            { variable: 'depth', level: '10 m' },
        ];
        const found = {
            'variables.1.style.classes.0.value': 'The value field is required.',
            'variables.0.style.min': 'Not a number.',
            style: 'sst: The lowest value must be below the highest.',
        };
        expect(namedErrors(found, sent, [sst, { ...deep, title: 'Depth at 10 m' }])).toEqual([
            'Depth at 10 m: The value field is required.',
            'sst: Not a number.',
            'sst: The lowest value must be below the highest.',
        ]);
    });
});

describe('drawing one change at a time', () => {
    it('ends at the last one asked for', async () => {
        const drawn: number[] = [];
        const done: (() => void)[] = [];
        const settled: number[] = [];
        const ask = latestOnly<number>(
            (value) => new Promise((resolve) => (drawn.push(value), done.push(resolve))),
            (value) => settled.push(value),
        );
        ask(1);
        ask(2);
        ask(3);
        expect(drawn).toEqual([1]);
        done[0]!();
        await new Promise((resolve) => setTimeout(resolve));
        expect(drawn).toEqual([1, 3]);
        expect(settled).toEqual([]);
        done[1]!();
        await new Promise((resolve) => setTimeout(resolve));
        expect(settled).toEqual([3]);
    });
});
