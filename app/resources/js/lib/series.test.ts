import { describe, expect, it } from 'vite-plus/test';

import type { MapVersion, Variable } from './dataset-map';
import type { Style } from './style';
import {
    atFromSearch,
    mapAt,
    namedErrors,
    searchWith,
    seriesPayload,
    styleOf,
    restyled,
    stepFor,
    timeOf,
} from './series';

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

describe('a change of the variable', () => {
    const variable = (name: string, times: (string | null)[]) => ({
        name,
        level: null,
        title: name,
        unit: null,
        range: null,
        times,
    });
    const series = [variable('heat', ['June', 'July']), variable('rain', ['July', 'August']), variable('ice', [null])];

    it('keeps the time where the new variable has it, and else starts at the first', () => {
        expect(stepFor(series, { variable: 0, step: 1 }, 1)).toBe(0);
        expect(stepFor(series, { variable: 1, step: 0 }, 0)).toBe(1);
        expect(stepFor(series, { variable: 0, step: 0 }, 1)).toBe(0);
        expect(stepFor(series, { variable: 0, step: 1 }, 2)).toBe(0);
    });

    it('names a time step by its date, and else by its number', () => {
        expect(timeOf(series[0], 1)).toBe('July');
        expect(timeOf(variable('wind', [null, null]), 1)).toBe('2 / 2');
        expect(timeOf(series[2], 0)).toBeNull();
    });
});

describe('colours of one variable on a map', () => {
    const ramp = (min: number) => ({ type: 'ramp' as const, min, max: 100, ramp: 'viridis' as const });
    const variable = (name: string) => ({ name, level: null, title: name, unit: null, range: null, times: [null] });
    const series = [variable('heat'), variable('rain')];
    const version = (style: Style | null) => ({ series, style }) as unknown as MapVersion;
    const entry = (name: string, min: number) => ({ variable: name, level: null, style: ramp(min) });

    it('is the style itself for a file with one map', () => {
        expect(restyled({ style: null } as unknown as MapVersion, null, 0, ramp(1))).toEqual(ramp(1));
    });

    it('keeps the colours of the other variables, as the dataset has them', () => {
        const saved: Style = { type: 'series', variables: [entry('heat', 1), entry('rain', 2)] };

        expect(restyled(version(saved), null, 1, ramp(3))).toEqual({
            type: 'series',
            variables: [entry('heat', 1), entry('rain', 3)],
        });
    });

    it('keeps what the map has set already, and not what the dataset has', () => {
        const own: Style = { type: 'series', variables: [entry('heat', 5)] };

        expect(restyled(version(null), own, 1, ramp(3))).toEqual({
            type: 'series',
            variables: [entry('heat', 5), entry('rain', 3)],
        });
    });
});
