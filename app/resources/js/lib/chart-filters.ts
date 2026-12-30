/** The conditions that leave rows out of a chart: what an author chooses, and what readers are told. */

import { dateText, valueText, type Question } from '@/lib/chart';
import type { ColumnType } from '@/lib/chart-editor';
import { msg, t } from '@/lib/i18n';

export type Filter = NonNullable<Question['filters']>[number];

export type Test =
    | 'equal'
    | 'not_equal'
    | 'less_than'
    | 'at_most'
    | 'more_than'
    | 'at_least'
    | 'one_of'
    | 'contains'
    | 'empty'
    | 'not_empty';

/** The limits of `geotrove_tables`. */
export const MOST_FILTERS = 20;
export const MOST_VALUES = 100;

/** A condition while it is typed. The value is a text, one of each line for a list. */
export interface Row {
    column: string;
    is: Test;
    text: string;
}

const ALWAYS: Test[] = ['empty', 'not_empty'];
const ORDERED: Test[] = ['equal', 'not_equal', 'less_than', 'at_most', 'more_than', 'at_least'];

export function testsOf(type: ColumnType): Test[] {
    if (type === 'boolean') return ['equal', ...ALWAYS];
    if (type === 'text') return ['equal', 'not_equal', 'one_of', 'contains', ...ALWAYS];
    if (type === 'date' || type === 'time') return [...ORDERED, ...ALWAYS];

    return [...ORDERED, 'one_of', ...ALWAYS];
}

export const needsValue = (is: Test) => !ALWAYS.includes(is);

/** What the test is called in the list that the author chooses from. */
export function testName(is: Test, type: ColumnType): string {
    const names: Record<Test, string> = {
        equal: msg('is'),
        not_equal: msg('is not'),
        less_than: msg('is less than'),
        at_most: msg('is at most'),
        more_than: msg('is more than'),
        at_least: msg('is at least'),
        one_of: msg('is one of'),
        contains: msg('contains'),
        empty: msg('is empty'),
        not_empty: msg('is not empty'),
    };
    const dated: Partial<Record<Test, string>> = {
        less_than: msg('is before'),
        at_most: msg('is at the latest'),
        more_than: msg('is after'),
        at_least: msg('is at the earliest'),
    };

    return t((type === 'date' || type === 'time' ? dated[is] : undefined) ?? names[is]);
}

/** The value of one text, or `undefined` if the server would refuse it. */
function valueFrom(text: string, type: ColumnType): string | number | boolean | undefined {
    if (type === 'text') return text === '' ? undefined : text;
    if (type === 'boolean') return text === 'false' ? false : true;
    if (type === 'date') return /^\d{4}-\d{2}-\d{2}$/.test(text) ? text : undefined;
    if (type === 'time') {
        // As the browser gives it, without seconds where they are zero, and without a zone.
        const parts = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2})(:\d{2}(\.\d+)?)?$/.exec(text);
        return parts ? `${parts[1]}${parts[2] ?? ':00'}Z` : undefined;
    }
    const number = text.trim() === '' ? NaN : Number(text);
    // A larger whole number would be rounded on its way.
    const isRounded = type === 'integer' && Number.isInteger(number) && !Number.isSafeInteger(number);

    return Number.isFinite(number) && !isRounded ? number : undefined;
}

/** The filter of a row, or `null` while it is not complete. */
export function filterOf({ column, is, text }: Row, type: ColumnType): Filter | null {
    if (!needsValue(is)) return { column, is };
    if (is === 'one_of') {
        const values = text
            .split('\n')
            .filter((line) => line !== '')
            .map((line) => valueFrom(line, type));
        const fits = values.length > 0 && values.length <= MOST_VALUES && !values.includes(undefined);

        return fits ? { column, is, value: values } : null;
    }
    const value = valueFrom(text, type);

    return value === undefined ? null : { column, is, value };
}

export function rowOf({ column, is, value }: Filter): Row {
    // Only a time ends in a Z, which its field cannot hold. A text keeps its own.
    const shown = (one: unknown) => {
        if (typeof one === 'number' || typeof one === 'boolean') return String(one);
        if (typeof one !== 'string') return '';

        return /^\d{4}-\d\d-\d\dT[\d:.]+Z$/.test(one) ? one.slice(0, -1) : one;
    };

    return { column, is: is as Test, text: Array.isArray(value) ? value.map(shown).join('\n') : shown(value) };
}

/** A value as a reader sees it. Texts are quoted, so that their spaces and ends can be seen. */
function said(value: unknown): string {
    if (typeof value === 'boolean') return value ? t('yes') : t('no');
    if (typeof value === 'number') return valueText(value);

    return dateText(String(value)) ?? `“${String(value)}”`;
}

/** One condition, such as “country” is “Peru”. */
export function conditionText({ column, is, value }: Filter): string {
    const isDate = typeof value === 'string' && dateText(value) !== undefined;
    const name = testName(is as Test, isDate ? 'date' : 'number');
    const condition = `“${column}” ${name}`;
    if (!needsValue(is as Test)) return condition;

    return `${condition} ${Array.isArray(value) ? value.map(said).join(', ') : said(value)}`;
}
