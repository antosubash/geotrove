/** What a chart shows: its question, as the API takes it, and its answer as points, bars and texts. */

import { dateInUtc } from '@/lib/chart-ticks';
import { formats, msg, t } from '@/lib/i18n';

export type ChartKind = 'number' | 'bars' | 'line';
export type Calculation = 'count' | 'sum' | 'mean' | 'min' | 'max';
export type Span = 'day' | 'month' | 'year';
export type Step = Span | number;

/** The body of a summary of the API. `docs/api.md` says what each field does. */
export interface Question {
    layer?: number | null;
    filters?: { column: string; is: string; value?: unknown }[];
    group_by?: (string | { column: string; step: Step })[];
    summaries?: { of: Calculation; column: string }[];
    lowest_first?: boolean;
    in_order?: boolean;
    limit?: number | null;
    /** One point for each of these columns, such as a column for each year. */
    across?: { of: Calculation; columns: string[] } | null;
}

/**
 * The same text for the same question, however it is written. The server gives back a saved one with every field that
 * was left out, and in an order of its own.
 */
export function questionKey(question: Question): string {
    return JSON.stringify(question, (_, value: unknown) => {
        if (value === null || value === false || (Array.isArray(value) && value.length === 0)) return undefined;
        if (typeof value !== 'object' || Array.isArray(value)) return value;

        return Object.fromEntries(Object.entries(value as object).sort(([a], [b]) => a.localeCompare(b)));
    });
}

/** Dates, infinity and very large whole numbers are texts, and an empty value is `null`. */
export type Cell = string | number | boolean | null;

export interface Answer {
    /** How many rows fit the question. */
    fitting: number;
    /** How many groups there are, also those that the answer leaves out. */
    group_count: number;
    groups: { values: Cell[]; rows: number; summaries: Cell[] }[];
}

/** A chart of a map, story or dashboard. */
export interface ChartPart {
    id: string;
    version_id: string;
    question: Question;
}

/** The kind of a chart in a story, which stores none. `presentation_checks.rs` has the same rule. */
export function kindOf(question: Question): ChartKind {
    if (question.across) return 'line';
    if (!question.group_by?.length) return 'number';

    return question.in_order ? 'line' : 'bars';
}

/** The names of the calculations. Pages translate them with `t`. */
export const measures: Record<Calculation, string> = {
    count: msg('Number of values in “:column”'),
    sum: msg('Sum of “:column”'),
    mean: msg('Mean of “:column”'),
    min: msg('Lowest value of “:column”'),
    max: msg('Highest value of “:column”'),
};

const acrossMeasures: Record<Calculation, string> = {
    count: msg('Number of values in each column from “:first” to “:last”'),
    sum: msg('Sum of each column from “:first” to “:last”'),
    mean: msg('Mean of each column from “:first” to “:last”'),
    min: msg('Lowest value of each column from “:first” to “:last”'),
    max: msg('Highest value of each column from “:first” to “:last”'),
};

/** What the numbers of a chart are. */
export function measureName(question: Question): string {
    const { across } = question;
    if (across) {
        // Names that are whole numbers are shown from the lowest up, whatever order the question has them in.
        const names = across.columns.every((name) => /^\d+$/.test(name))
            ? [...across.columns].sort((a, b) => Number(a) - Number(b))
            : across.columns;

        return t(acrossMeasures[across.of], { first: names[0]!, last: names.at(-1)! });
    }
    const summary = question.summaries?.[0];

    return summary ? t(measures[summary.of], { column: summary.column }) : t('Number of rows');
}

/** The column that a chart is grouped by, with its step. */
export function groupingOf(question: Question): { column: string; step?: Step } | undefined {
    const grouping = question.group_by?.[0];

    return typeof grouping === 'string' ? { column: grouping } : grouping;
}

/** The number, or other value, that a chart shows of a group. */
export function valueOf(group: Answer['groups'][number]): Cell {
    return group.summaries.length > 0 ? group.summaries[0]! : group.rows;
}

const asNumber = (value: Cell) => (typeof value === 'number' ? value : null);

export function numberText(value: number): string {
    const size = Math.abs(value);
    const isExtreme = size >= 1e15 || (size > 0 && size < 1e-6);

    return value.toLocaleString(
        formats(),
        isExtreme
            ? { notation: 'scientific', maximumSignificantDigits: 4 }
            : size >= 1
              ? { maximumFractionDigits: 2 }
              : { maximumSignificantDigits: 4 },
    );
}

/** A result as a person reads it. */
export function valueText(value: Cell): string {
    if (value === null) return t('No value');

    return typeof value === 'number' ? numberText(value) : (dateText(value) ?? String(value));
}

/** A number beside an axis that spans `spread`. Large ones are short, unless they would then look the same. */
export function axisNumber(value: number, spread: number): string {
    const isShort = Math.abs(value) >= 10_000 && spread >= Math.abs(value) / 10;

    return isShort
        ? value.toLocaleString(formats(), { notation: 'compact', maximumFractionDigits: 2 })
        : numberText(value);
}

/** The start of a step, without the errors of adding steps up. Up to four digits have no separator: it can be a year. */
export function placeText(value: number): string {
    return value.toLocaleString(formats(), { useGrouping: Math.abs(value) >= 10_000, maximumSignificantDigits: 12 });
}

const DATES: Record<Span, Intl.DateTimeFormatOptions> = {
    day: { day: 'numeric', month: 'long', year: 'numeric' },
    month: { month: 'long', year: 'numeric' },
    year: { year: 'numeric' },
};

/** What a group is called: its value, or the span of its step. */
export function groupName(value: Cell, step?: Step): string {
    if (value === null) return t('No value');
    if (typeof step === 'number' && typeof value === 'number') {
        return t(':from to under :to', { from: placeText(value), to: placeText(value + step) });
    }
    if (typeof step === 'string' && typeof value === 'string') {
        const time = timeOf(value);
        if (time !== undefined) {
            return dateInUtc(time, DATES[step]);
        }
    }

    // Whole and without separators, because it can be a code or an id. Only the largest and smallest have an exponent.
    return typeof value === 'number' && !String(value).includes('e')
        ? value.toLocaleString(formats(), { useGrouping: false, maximumFractionDigits: 20 })
        : (dateText(value) ?? String(value));
}

/** A date or a time, or `undefined` for anything else. */
export function dateText(value: Cell): string | undefined {
    const time = timeOf(value);
    if (time === undefined) return undefined;
    const text = String(value);

    return dateInUtc(time, {
        ...DATES.day,
        ...(text.includes('T') && { hour: '2-digit', minute: '2-digit', second: '2-digit' }),
        ...(text.endsWith('Z') && { timeZoneName: 'short' }),
    });
}

/** The milliseconds of a date or a time. One without a zone counts as UTC, so that every reader sees the same. */
function timeOf(value: Cell): number | undefined {
    // The server writes a sign before years that do not have four digits. JavaScript wants six digits after it.
    const parts = typeof value === 'string' && /^([+-]?)(\d{4,6})(-\d\d-\d\d)(T[\d:.]+)?(Z?)$/.exec(value);
    if (!parts) return undefined;
    const [, sign, year, day, clock] = parts;
    const time = Date.parse(`${sign}${sign ? year!.padStart(6, '0') : year}${day}${clock ? `${clock}Z` : ''}`);

    // A text such as 2023-02-29 is no date, but JavaScript would go on into March.
    return new Date(time).getUTCDate() === Number(day!.slice(-2)) ? time : undefined;
}

export interface Point {
    x: number;
    /** `null` ends the line, and the next point starts it again. */
    value: number | null;
    name: string;
    text: string;
    /** No line reaches it, so it needs a mark to be seen. */
    isAlone: boolean;
}

export interface Line {
    scale: 'time' | 'number' | 'none';
    points: Point[];
    /** The rows without a value on the axis. */
    unplaced: number;
    /** The rows whose value is infinite, for which an axis has no place. */
    infinite: number;
}

/** The groups of an answer, in their order, as the points of a line that ends where steps are missing. */
export function lineOf(question: Question, answer: Answer): Line {
    const step = groupingOf(question)?.step;
    // In a column of texts, the word is a text like any other.
    const hasNumbers = answer.groups.some((group) => typeof group.values[0] === 'number');
    const isInfinite = (value: Cell) => hasNumbers && (value === 'Infinity' || value === '-Infinity');
    const rowsWith = (is: (value: Cell) => boolean) =>
        answer.groups.reduce((sum, group) => sum + (is(group.values[0]!) ? group.rows : 0), 0);
    const groups = answer.groups.filter(({ values }) => values[0] !== null && !isInfinite(values[0]!));
    const places = groups.map((group) => group.values[0]!);
    const times = places.map(timeOf);
    const scale = times.every((time) => time !== undefined)
        ? 'time'
        : places.every((place) => typeof place === 'number')
          ? 'number'
          : 'none';

    const points: Point[] = [];
    groups.forEach((group, index) => {
        const x = scale === 'time' ? times[index]! : scale === 'number' ? (places[index] as number) : index;
        const before = points.at(-1);
        if (before && scale !== 'none' && step !== undefined && !follows(before.x, x, step)) {
            points.push({ x: (before.x + x) / 2, value: null, name: '', text: '', isAlone: false });
        }
        const value = valueOf(group);
        const name = groupName(places[index]!, step);
        points.push({ x, value: asNumber(value), name, text: valueText(value), isAlone: false });
    });
    points.forEach((point, index) => {
        const ends = [points[index - 1], points[index + 1]].every((beside) => (beside?.value ?? null) === null);
        point.isAlone = point.value !== null && ends;
    });

    return { scale, points, unplaced: rowsWith((value) => value === null), infinite: rowsWith(isInfinite) };
}

/** Whether no step is missing between two places. */
function follows(before: number, after: number, step: Step): boolean {
    if (typeof step === 'number') return after - before < step * 1.5;
    const [from, to] = [new Date(before), new Date(after)];
    if (step === 'day') return after - before <= 24 * 60 * 60 * 1000;
    const years = to.getUTCFullYear() - from.getUTCFullYear();

    return (step === 'year' ? years : years * 12 + to.getUTCMonth() - from.getUTCMonth()) <= 1;
}

export interface Bar {
    name: string;
    /** `null` for what is no number. */
    value: number | null;
    text: string;
    /** Where the bar starts and how long it is, in percent of the width. */
    start: number;
    size: number;
}

/** The groups of an answer as bars from a common zero. */
export function barsOf(question: Question, answer: Answer): Bar[] {
    const step = groupingOf(question)?.step;
    const numbers = answer.groups.map((group) => asNumber(valueOf(group)) ?? 0);
    const lowest = Math.min(0, ...numbers);
    // Divided first, or the spread of the largest numbers would be infinite.
    const most = Math.max(0, ...numbers);
    const share = (value: number) => {
        const unit = Math.max(most, -lowest) || 1;

        return (value / unit / (most / unit - lowest / unit || 1)) * 100;
    };

    return answer.groups.map((group, index) => {
        const value = numbers[index]!;

        return {
            name: groupName(group.values[0] ?? null, step),
            value: asNumber(valueOf(group)),
            text: valueText(valueOf(group)),
            start: share(Math.min(0, value)) - share(lowest),
            size: Math.abs(share(value)),
        };
    });
}
