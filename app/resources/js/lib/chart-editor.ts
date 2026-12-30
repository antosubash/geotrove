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
    const { group_by, in_order: _, limit, lowest_first, summaries, ...rest } = question;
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
