import { describe, expect, it } from 'vite-plus/test';

import { conditionText, filterOf, rowOf, testsOf } from './chart-filters';

describe('filterOf', () => {
    it('takes the value as the type of the column', () => {
        expect(filterOf({ column: 'rain', is: 'at_least', text: ' 2.5 ' }, 'number')).toEqual({
            column: 'rain',
            is: 'at_least',
            value: 2.5,
        });
        expect(filterOf({ column: 'wet', is: 'equal', text: 'false' }, 'boolean')).toEqual({
            column: 'wet',
            is: 'equal',
            value: false,
        });
        expect(filterOf({ column: 'on', is: 'more_than', text: '2024-05-31' }, 'date')?.value).toBe('2024-05-31');
    });

    it('keeps the spaces of a text, and takes one value from each line of a list', () => {
        expect(filterOf({ column: 'c', is: 'equal', text: ' Austria ' }, 'text')?.value).toBe(' Austria ');
        expect(filterOf({ column: 'c', is: 'one_of', text: 'Austria\n\nPeru ' }, 'text')?.value).toEqual([
            'Austria',
            'Peru ',
        ]);
        expect(filterOf({ column: 'n', is: 'one_of', text: '1\n2' }, 'integer')?.value).toEqual([1, 2]);
    });

    it('adds the zone of UTC to a time', () => {
        expect(filterOf({ column: 'at', is: 'less_than', text: '2024-05-31T12:00' }, 'time')?.value).toBe(
            '2024-05-31T12:00:00Z',
        );
    });

    it('needs no value to look for empty ones', () => {
        expect(filterOf({ column: 'c', is: 'empty', text: 'left over' }, 'text')).toEqual({ column: 'c', is: 'empty' });
    });

    it('is nothing while the value is not one that the server takes', () => {
        expect(filterOf({ column: 'c', is: 'equal', text: '' }, 'text')).toBeNull();
        expect(filterOf({ column: 'n', is: 'equal', text: 'many' }, 'number')).toBeNull();
        expect(filterOf({ column: 'n', is: 'equal', text: '  ' }, 'number')).toBeNull();
        expect(filterOf({ column: 'n', is: 'equal', text: '1.5e400' }, 'number')).toBeNull();
        expect(filterOf({ column: 'n', is: 'equal', text: '9007199254740993' }, 'integer')).toBeNull();
        expect(filterOf({ column: 'd', is: 'equal', text: '' }, 'date')).toBeNull();
        expect(filterOf({ column: 'c', is: 'one_of', text: '\n' }, 'text')).toBeNull();
        expect(filterOf({ column: 'n', is: 'one_of', text: '1\nx' }, 'number')).toBeNull();
        expect(filterOf({ column: 'c', is: 'one_of', text: Array(101).fill('a').join('\n') }, 'text')).toBeNull();
    });
});

describe('rowOf', () => {
    it('shows a stored filter so that it reads back the same', () => {
        for (const [filter, type] of [
            [{ column: 'c', is: 'one_of', value: ['a', 'b '] }, 'text'],
            [{ column: 'at', is: 'at_most', value: '2024-05-31T12:00:00Z' }, 'time'],
            [{ column: 'wet', is: 'not_equal', value: true }, 'boolean'],
            [{ column: 'n', is: 'not_empty' }, 'number'],
        ] as const) {
            expect(filterOf(rowOf({ ...filter }), type)).toEqual(filter);
        }
    });
});

describe('testsOf', () => {
    it('offers what fits the column', () => {
        expect(testsOf('text')).toContain('contains');
        expect(testsOf('text')).not.toContain('at_least');
        expect(testsOf('number')).toContain('at_least');
        expect(testsOf('boolean')).toEqual(['equal', 'empty', 'not_empty']);
    });
});

describe('conditionText', () => {
    it('says which rows are counted', () => {
        expect(conditionText({ column: 'country', is: 'equal', value: 'Peru' })).toBe('“country” is “Peru”');
        expect(conditionText({ column: 'rain', is: 'at_least', value: 2 })).toBe('“rain” is at least 2');
        expect(conditionText({ column: 'on', is: 'more_than', value: '2024-05-31' })).toMatch(/^“on” is after .*2024/);
        expect(conditionText({ column: 'c', is: 'one_of', value: ['a', 'b'] })).toBe('“c” is one of “a”, “b”');
        expect(conditionText({ column: 'c', is: 'empty' })).toBe('“c” is empty');
        expect(conditionText({ column: 'wet', is: 'equal', value: false })).toBe('“wet” is no');
    });
});
