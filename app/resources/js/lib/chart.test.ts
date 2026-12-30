import { afterEach, describe, expect, it } from 'vite-plus/test';

import {
    axisNumber,
    barsOf,
    questionKey,
    groupName,
    kindOf,
    lineOf,
    measureName,
    numberText,
    valueText,
    type Answer,
    type Question,
} from './chart';
import { useTable } from './i18n';

const group = (value: Answer['groups'][number]['values'][number], summary: number | string | null, rows = 1) => ({
    values: [value],
    rows,
    summaries: [summary],
});
const answer = (groups: Answer['groups'], group_count = groups.length): Answer => ({ fitting: 1, group_count, groups });
const mean = [{ of: 'mean', column: 'rain' }] as const;
const by = (step?: 'day' | 'month' | 'year' | number): Question => ({
    group_by: [step === undefined ? 'at' : { column: 'at', step }],
    summaries: [...mean],
    in_order: true,
});
const values = (line: ReturnType<typeof lineOf>) => line.points.map((point) => point.value);

afterEach(() => useTable('en', {}));

describe('the kind of a chart without a tile', () => {
    it('comes from its question, as on the server', () => {
        expect(kindOf({})).toBe('number');
        expect(kindOf({ group_by: ['country'] })).toBe('bars');
        expect(kindOf({ group_by: ['year'], in_order: true })).toBe('line');
        expect(kindOf({ across: { of: 'sum', columns: ['1990'] } })).toBe('line');
    });
});

describe('a line', () => {
    it('has a gap where days are missing', () => {
        const found = answer([group('2024-02-28', 1), group('2024-02-29', 2), group('2024-03-02', 3)]);

        expect(values(lineOf(by('day'), found))).toEqual([1, 2, null, 3]);
    });

    it('knows that months and years differ in length', () => {
        const months = answer(['2024-01-01', '2024-02-01', '2024-03-01', '2024-05-01'].map((day) => group(day, 1)));
        const years = answer(['2023-01-01', '2024-01-01', '2025-01-01', '2027-01-01'].map((day) => group(day, 1)));

        expect(values(lineOf(by('month'), months))).toEqual([1, 1, 1, null, 1]);
        expect(values(lineOf(by('year'), years))).toEqual([1, 1, 1, null, 1]);
    });

    it('has a gap where steps of a number are missing, also if they are no whole numbers', () => {
        const found = answer([0.1, 0.2, 0.30000000000000004, 0.5].map((at) => group(at, 1)));

        expect(values(lineOf(by(0.1), found))).toEqual([1, 1, 1, null, 1]);
    });

    it('joins what follows on another without steps, as nobody knows how far apart it should be', () => {
        const found = answer([group('2020-01-01', 1), group('2024-01-01', 2)]);
        const line = lineOf(by(), found);

        expect(values(line)).toEqual([1, 2]);
        expect(line.scale).toBe('time');
        expect(line.points[1]!.x).toBe(Date.UTC(2024, 0, 1));
    });

    it('leaves out the rows without a value on the axis, and counts them', () => {
        const line = lineOf(by('day'), answer([group('2024-01-01', 1), group(null, 9, 1200)]));

        expect(values(line)).toEqual([1]);
        expect(line.unplaced).toBe(1200);
    });

    it('marks the points that no line would show', () => {
        const found = answer(
            [
                ['2024-01-01', 1],
                ['2024-01-02', 2],
                ['2024-01-03', null],
                ['2024-01-04', 3],
                ['2024-01-06', 4],
            ].map(([day, value]) => group(day as string, value as number | null)),
        );

        const alone = lineOf(by('day'), found).points.filter((point) => point.isAlone);
        expect(alone.map((point) => point.value)).toEqual([3, 4]);
    });

    it('puts texts one after the other', () => {
        const line = lineOf(by(), answer([group('low', 1), group('middle', 2)]));

        expect(line.scale).toBe('none');
        expect(line.points.map((point) => [point.x, point.name])).toEqual([
            [0, 'low'],
            [1, 'middle'],
        ]);
    });

    it('leaves out infinite places, and keeps the distances of the others', () => {
        const found = answer([group(0, 1), group(1, 2), group(100, 3), group('Infinity', 4, 7)]);
        const line = lineOf(by(), found);

        expect(line).toMatchObject({ scale: 'number', unplaced: 0, infinite: 7 });
        expect(line.points.map((point) => point.x)).toEqual([0, 1, 100]);
    });

    it('reads years of more than four digits and before our era, so that one typing error changes no scale', () => {
        const days = ['-0044-03-15', '2000-01-01', '+20000-01-01'].map((day) => group(day, 1));
        const line = lineOf(by('year'), answer(days));

        expect(line.scale).toBe('time');
        expect(line.points.filter((point) => point.name).map((point) => new Date(point.x).getUTCFullYear())).toEqual([
            -44, 2000, 20000,
        ]);
    });

    it('reads a time without a zone as the file says it', () => {
        const line = lineOf(by(), answer([group('2024-07-01T12:00:00', 1)]));

        expect(line.points[0]!.x).toBe(Date.UTC(2024, 6, 1, 12));
    });
});

describe('bars', () => {
    it('start at zero, on both sides of it if there are values below', () => {
        const bars = barsOf({ group_by: ['at'], summaries: [...mean] }, answer([group('a', 30), group('b', -10)]));

        expect(bars.map(({ start, size }) => [start, size])).toEqual([
            [25, 75],
            [0, 25],
        ]);
    });

    it('have no length without a number', () => {
        const bars = barsOf(
            { group_by: ['at'], summaries: [...mean] },
            answer([group('a', null), group('b', 'inf'), group(null, 0)]),
        );

        expect(bars.map(({ size, name, text }) => [size, name, text])).toEqual([
            [0, 'a', 'No value'],
            [0, 'b', 'inf'],
            [0, 'No value', '0'],
        ]);
    });

    it('count rows if the question names no summary', () => {
        const [bar] = barsOf({ group_by: ['at'] }, answer([{ values: ['a'], rows: 1234, summaries: [] }]));

        expect(bar).toMatchObject({ text: (1234).toLocaleString(), size: 100 });
    });
});

describe('names of groups', () => {
    it('say the span of the step', () => {
        useTable('de', { ':from to under :to': ':from bis unter :to' });

        expect(groupName('2024-03-01', 'month')).toBe('März 2024');
        expect(groupName('2024-01-01', 'year')).toBe('2024');
        expect(groupName('2024-03-09', 'day')).toBe('9. März 2024');
        expect(groupName(0.2, 0.1)).toBe('0,2 bis unter 0,3');
        expect(groupName(1990, 10)).toBe('1990 bis unter 2000');
        expect(groupName(500_000, 500_000)).toBe('500.000 bis unter 1.000.000');
    });

    it('are the values without a step, whole and in the language of the reader', () => {
        useTable('de', {});

        expect(groupName(2024)).toBe('2024');
        expect(groupName(1.5)).toBe('1,5');
        // Such as a postcode or an id.
        expect(groupName(10115)).toBe('10115');
        expect(groupName(1234567890123456)).toBe('1234567890123456');
        expect(groupName(false)).toBe('false');
        expect(groupName('2024-03-01')).toBe('1. März 2024');
        expect(groupName('2024-03-01T18:30:00')).toBe('1. März 2024 um 18:30:00');
        expect(groupName('2024-03-01T18:30:00Z')).toBe('1. März 2024 um 18:30:00 UTC');
    });

    it('stay as they are if they are no date that JavaScript knows', () => {
        expect(groupName('-inf', 'day')).toBe('-inf');
        // JavaScript would make the first of March of it.
        expect(groupName('2023-02-29')).toBe('2023-02-29');
    });

    it('tell years before our era and very small numbers apart from others', () => {
        useTable('de', {});

        expect(groupName('-0044-03-15')).toBe('15. März 45 v. Chr.');
        expect(groupName('-0044-01-01', 'year')).toBe('45 v. Chr.');
        expect(groupName('0045-01-01', 'year')).toBe('45');
        expect(groupName(1e-30)).toBe('1e-30');
        expect(groupName(1e300)).toBe('1e+300');
    });
});

describe('numbers', () => {
    it('are short enough to read', () => {
        useTable('de', {});

        expect(numberText(1234567.891)).toBe('1.234.567,89');
        expect(numberText(0.000123456)).toBe('0,0001235');
        expect(numberText(1e300).length).toBeLessThan(12);
        expect(valueText('2024-03-01')).toBe('1. März 2024');
    });

    it('stay apart on an axis that shows a small part of large numbers', () => {
        useTable('en', {});

        expect(axisNumber(1_000_100, 200)).not.toBe(axisNumber(1_000_200, 200));
        expect(axisNumber(1_000_000, 2_000_000)).toBe('1M');
    });
});

describe('what a chart shows', () => {
    it('is named by its calculation and column', () => {
        expect(measureName({})).toBe('Number of rows');
        expect(measureName({ across: { of: 'sum', columns: ['1990', '1991', '1992'] } })).toBe(
            'Sum of each column from “1990” to “1992”',
        );
        expect(measureName({ across: { of: 'max', columns: ['2024', '2000'] } })).toBe(
            'Highest value of each column from “2000” to “2024”',
        );
        expect(measureName({ summaries: [...mean] })).toBe('Mean of “rain”');
    });
});

describe('a question', () => {
    it('reads the same before and after the server has saved it', () => {
        const sent = { layer: 1, group_by: [{ column: 'day', step: 'month' as const }], in_order: true };
        const saved = {
            layer: 1,
            filters: [],
            group_by: [{ step: 'month' as const, column: 'day' }],
            summaries: [],
            lowest_first: false,
            in_order: true,
            limit: null,
        };
        expect(questionKey(saved)).toBe(questionKey(sent));
        expect(questionKey({ layer: 2 })).not.toBe(questionKey({ layer: 1 }));
    });
});
