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
export const MOST_ACROSS = 200;

/** What the name of a column has before its year, such as `pop_` of `pop_1990`, if it ends in one. */
const seriesOf = (name: string) => /^([A-Za-z_ ]{0,8})(1[6-9]|2[01])\d\d$/.exec(name)?.[1];

/** The latest columns of numbers that are named after a year, of the largest series with at least three of them. */
function yearColumns(columns: Column[]): string[] {
    const series = new Map<string, string[]>();
    for (const column of columns.filter(isNumeric)) {
        const before = seriesOf(column.name);
        if (before !== undefined) series.set(before, [...(series.get(before) ?? []), column.name]);
    }
    const longest = [...series.values()].sort((a, b) => b.length - a.length)[0] ?? [];
    // By year, because a file may have the newest first.
    longest.sort((a, b) => Number(a.slice(-4)) - Number(b.slice(-4)));

    return longest.length >= 3 ? longest.slice(-MOST_ACROSS) : [];
}

/** What a line across columns takes without a choice by its author. */
export function firstAcross(columns: Column[]): string[] {
    const years = yearColumns(columns);

    return years.length > 0
        ? years
        : columns
              .filter(isNumeric)
              .slice(0, MOST_ACROSS)
              .map(({ name }) => name);
}

/**
 * The columns of numbers from the one that was just picked to the other end, in the order of the file. Between two years
 * of one series, only those of the series count. If there are too many, the other end moves.
 */
export function columnsBetween(columns: Column[], picked: string, other: string): string[] {
    const series = seriesOf(picked);
    const one = series !== undefined && seriesOf(other) === series;
    const names = columns
        .filter(isNumeric)
        .map(({ name }) => name)
        .filter((name) => !one || seriesOf(name) === series);
    const from = names.indexOf(picked);
    if (from < 0) return [];
    const to = names.indexOf(other);

    if (to < 0) return [picked];

    return from <= to
        ? names.slice(from, Math.min(to + 1, from + MOST_ACROSS))
        : names.slice(Math.max(to, from - MOST_ACROSS + 1), from + 1);
}

/** A line along the values of one column, from one across several. */
export function inColumn(question: Question, column: Column): Question {
    const { across: _, ...rest } = question;

    return { ...withGroup(rest, column), in_order: true };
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
