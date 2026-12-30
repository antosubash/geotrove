/** Changes to the question of a chart that keep it one that the chart can draw. */

import { groupingOf, type Calculation, type ChartKind, type Question, type Step } from '@/lib/chart';

/** The names of the API. */
export type ColumnType = 'boolean' | 'integer' | 'number' | 'date' | 'time' | 'text';

export interface Column {
    name: string;
    type: ColumnType;
}

/** A layer of a vector file, as the page of a draft gets it in `tables`. */
export interface TableLayer {
    /** Its number, from 1. */
    layer: number;
    name: string;
    columns: Column[];
}

/** How many bars there can be. The server gives 100 groups at most, unless they come in their own order. */
const MOST_BARS = 100;
export const BAR_LIMITS = [5, 10, 20, 50, MOST_BARS];
/** What the server gives without a limit. */
export const USUAL_BARS = 20;

export const isNumeric = ({ type }: Column) => type === 'integer' || type === 'number';

/** As the server has it. */
const MOST_ACROSS = 200;

/** The columns of numbers that are named after a year, such as `1990` or `y1990`, if they look like a series. */
function yearColumns(columns: Column[]): string[] {
    const years = columns.filter(
        (column) => isNumeric(column) && /^[A-Za-z_ ]{0,8}(1[6-9]|2[01])\d\d$/.test(column.name),
    );

    return years.length >= 3 ? years.slice(0, MOST_ACROSS).map(({ name }) => name) : [];
}

/** The columns of numbers from one to another, in the order of the file. */
export function columnsBetween(columns: Column[], one: string, other: string): string[] {
    const names = columns.filter(isNumeric).map(({ name }) => name);
    const [from, to] = [names.indexOf(one), names.indexOf(other)].sort((a, b) => a - b);

    return names.slice(Math.max(from!, 0), to! + 1).slice(0, MOST_ACROSS);
}

/** A line with a point for each of these columns, which keeps the filters and, if it can, what was calculated. */
export function withAcross(question: Question, names: string[]): Question {
    const { layer, filters, across, summaries } = question;

    return {
        layer,
        ...(filters && { filters }),
        across: { of: across?.of ?? summaries?.[0]?.of ?? 'sum', columns: names },
    };
}
export const isDated = ({ type }: Column) => type === 'date' || type === 'time';

/** Whether a chart of this kind can have a bar or a point for each value of the column. */
export function canGroup(kind: ChartKind, column: Column): boolean {
    return kind === 'bars' || (kind === 'line' && (isNumeric(column) || isDated(column)));
}

/** Whether a layer with these columns can have a chart of this kind. */
export function canBe(kind: ChartKind, columns: Column[]): boolean {
    return kind === 'number' || columns.some((column) => canGroup(kind, column));
}

/** What a chart can calculate from a column. Only a chart of one number can show a date. */
export function calculationsOf(kind: ChartKind, column: Column): Calculation[] {
    if (isNumeric(column)) return ['sum', 'mean', 'min', 'max', 'count'];

    return kind === 'number' && isDated(column) ? ['min', 'max', 'count'] : ['count'];
}

/** The number of rows of a layer. */
export function freshQuestion(layer: number): Question {
    return { layer };
}

export function withKind(question: Question, kind: ChartKind, columns: Column[]): Question {
    if (kind === 'line') {
        if (question.across) return question;
        const years = yearColumns(columns);
        if (years.length > 0) return withAcross(question, years);
    }
    const { group_by, in_order: _, limit, lowest_first, summaries, across: __, ...rest } = question;
    const summary = summaries?.[0];
    const of = columns.find(({ name }) => name === summary?.column);
    const kept =
        summary && of && calculationsOf(kind, of).includes(summary.of) ? { ...rest, summaries: [summary] } : rest;
    if (kind === 'number') return kept;

    const by = columns.find(({ name }) => name === groupingOf(question)?.column);
    const first = columns.find((column) => canGroup(kind, column));
    const grouped = by && canGroup(kind, by) ? { ...kept, group_by } : first ? withGroup(kept, first) : kept;

    return kind === 'line'
        ? { ...grouped, in_order: true }
        : { ...grouped, limit: Math.min(limit ?? USUAL_BARS, MOST_BARS), ...(lowest_first && { lowest_first }) };
}

export function withGroup(question: Question, column: Column): Question {
    return { ...question, group_by: [isDated(column) ? { column: column.name, step: 'month' } : column.name] };
}

export function withStep(question: Question, step: Step | undefined): Question {
    const column = groupingOf(question)?.column;
    if (column === undefined) return question;

    return { ...question, group_by: [step === undefined ? column : { column, step }] };
}

/** Without a calculation, a chart shows the number of rows. */
export function withMeasure(question: Question, summary: { of: Calculation; column: string } | undefined): Question {
    const { summaries: _, ...rest } = question;

    return summary ? { ...rest, summaries: [summary] } : rest;
}

export function withFilters(question: Question, filters: NonNullable<Question['filters']>): Question {
    const { filters: _, ...rest } = question;

    return filters.length > 0 ? { ...rest, filters } : rest;
}

export type Order = 'highest' | 'lowest' | 'own';

export function orderOf({ in_order, lowest_first }: Question): Order {
    return in_order ? 'own' : lowest_first ? 'lowest' : 'highest';
}

export function withOrder(question: Question, order: Order): Question {
    const { in_order: _, lowest_first: __, limit, ...rest } = question;

    return {
        ...rest,
        ...(limit && { limit: Math.min(limit, MOST_BARS) }),
        ...(order === 'own' && { in_order: true }),
        ...(order === 'lowest' && { lowest_first: true }),
    };
}
