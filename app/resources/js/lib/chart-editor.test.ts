import { describe, expect, it } from 'vite-plus/test';

import {
    canBe,
    canGroup,
    freshQuestion,
    withGroup,
    withKind,
    withMeasure,
    withOrder,
    withStep,
    type Column,
    columnsBetween,
    inColumn,
} from './chart-editor';

const columns: Column[] = [
    { name: 'country', type: 'text' },
    { name: 'measured_on', type: 'date' },
    { name: 'rain', type: 'number' },
];
const filters = [{ column: 'country', is: 'not_empty' }];
const sum = [{ of: 'sum', column: 'rain' }] as const;

describe('another kind of chart', () => {
    it('is a number without groups', () => {
        const bars = {
            layer: 2,
            filters,
            group_by: ['country'],
            summaries: [...sum],
            limit: 10,
            lowest_first: true,
        };

        expect(withKind(bars, 'number', columns)).toEqual({ layer: 2, filters, summaries: sum });
    });

    it('groups bars by the first column, and gives a limited number of them', () => {
        expect(withKind({ layer: 1 }, 'bars', columns)).toEqual({ layer: 1, group_by: ['country'], limit: 20 });
    });

    it('draws a line only over dates and numbers, in their order and without a limit', () => {
        const bars = { layer: 1, group_by: ['country'], limit: 10, lowest_first: true };

        expect(withKind(bars, 'line', columns)).toEqual({
            layer: 1,
            group_by: [{ column: 'measured_on', step: 'month' }],
            in_order: true,
        });
    });

    it('keeps the column and its step where it can', () => {
        const line = { layer: 1, group_by: [{ column: 'rain', step: 5 }], in_order: true };

        expect(withKind(line, 'bars', columns).group_by).toEqual(line.group_by);
        expect(withKind(withKind(line, 'bars', columns), 'line', columns)).toEqual(line);
    });

    it('drops a result that is no number, which only a number can show', () => {
        const first = { layer: 1, summaries: [{ of: 'min' as const, column: 'measured_on' }] };

        expect(withKind(first, 'number', columns).summaries).toEqual(first.summaries);
        expect(withKind(first, 'bars', columns).summaries).toBeUndefined();
    });
});

it('groups a date by month until its author chooses another step', () => {
    const question = withGroup({ layer: 1 }, columns[1]!);

    expect(question.group_by).toEqual([{ column: 'measured_on', step: 'month' }]);
    expect(withStep(question, 'year').group_by).toEqual([{ column: 'measured_on', step: 'year' }]);
    expect(withStep(question, undefined).group_by).toEqual(['measured_on']);
    expect(withGroup(question, columns[2]!).group_by).toEqual(['rain']);
});

it('never asks for more bars than the server gives', () => {
    const line = { layer: 1, group_by: ['rain'], in_order: true, limit: 500 };

    expect(withKind(line, 'bars', columns).limit).toBe(100);
    expect(withOrder(line, 'highest')).toEqual({ layer: 1, group_by: ['rain'], limit: 100 });
    expect(withOrder(line, 'lowest').lowest_first).toBe(true);
});

it('counts rows without a calculation', () => {
    expect(withMeasure({ layer: 1, summaries: [...sum] }, undefined)).toEqual({ layer: 1 });
    expect(withMeasure({ layer: 1 }, { of: 'sum', column: 'rain' }).summaries).toEqual(sum);
});

it('starts with the number of rows of the first layer', () => {
    expect(freshQuestion(1)).toEqual({ layer: 1 });
});

it('knows which columns a line can run over', () => {
    expect(columns.map((column) => canGroup('line', column))).toEqual([false, true, true]);
    expect(columns.every((column) => canGroup('bars', column))).toBe(true);
    expect(canBe('line', columns)).toBe(true);
    expect(canBe('line', columns.slice(0, 1))).toBe(false);
    expect((['number', 'bars'] as const).map((kind) => canBe(kind, []))).toEqual([true, false]);
});

describe('a line across several columns', () => {
    const column = (name: string, type: Column['type'] = 'number'): Column => ({ name, type });
    const wide = [column('country', 'text'), column('1990'), column('1991'), column('1992')];

    it('is offered for columns that are named after years', () => {
        expect(withKind({ layer: 1 }, 'line', wide).across).toEqual({ of: 'sum', columns: ['1990', '1991', '1992'] });
        const coded = [column('country', 'text'), column('y1990'), column('y1991'), column('y1992')];
        expect(withKind({ layer: 1 }, 'line', coded).across?.columns).toEqual(['y1990', 'y1991', 'y1992']);
        // A year in one column, with two numbers beside it, is not that.
        const long = [column('year', 'integer'), column('people'), column('area')];
        expect(withKind({ layer: 1 }, 'line', long).across).toBeUndefined();
    });

    it('is not kept by bars or a number', () => {
        const line = withKind({ layer: 1 }, 'line', wide);
        expect(withKind(line, 'bars', wide)).not.toHaveProperty('across');
        expect(withKind(line, 'number', wide)).toEqual({ layer: 1 });
    });

    it('takes all numbers from one column to another', () => {
        const mixed = [column('a'), column('note', 'text'), column('b'), column('c')];
        expect(columnsBetween(mixed, 'c', 'a')).toEqual(['a', 'b', 'c']);
        expect(columnsBetween(mixed, 'b', 'b')).toEqual(['b']);
    });

    it('keeps one series apart from another', () => {
        const two = [1990, 2000, 2010].flatMap((year) => [column(`pop_${year}`), column(`gdp_${year}`)]);
        two.push(column('pop_2020'), column('id'));
        const pop = ['pop_1990', 'pop_2000', 'pop_2010', 'pop_2020'];
        expect(withKind({ layer: 1 }, 'line', two).across?.columns).toEqual(pop);
        expect(columnsBetween(two, 'pop_2000', 'pop_2020')).toEqual(pop.slice(1));
    });

    it('takes the latest years, and moves the other end when the picked one needs it', () => {
        const long = Array.from({ length: 301 }, (_, index) => column(String(1800 + index)));
        const chosen = withKind({ layer: 1 }, 'line', long).across!.columns;
        expect([chosen.length, chosen[0], chosen.at(-1)]).toEqual([200, '1901', '2100']);
        const early = columnsBetween(long, '1800', '2100');
        expect([early[0], early.at(-1)]).toEqual(['1800', '1999']);
        const late = columnsBetween(long, '2050', '1800');
        expect([late[0], late.at(-1)]).toEqual(['1851', '2050']);
    });

    it('goes back to the values of one column', () => {
        const back = inColumn(withKind({ layer: 1 }, 'line', wide), column('1990'));
        expect(back).not.toHaveProperty('across');
        expect(back).toMatchObject({ group_by: ['1990'], in_order: true });
    });
});
