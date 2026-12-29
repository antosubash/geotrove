import { formats } from '@/lib/i18n';

/** A date in UTC, so that every reader sees the same. Years before our era say so. */
export function dateInUtc(time: number, options: Intl.DateTimeFormatOptions): string {
    const date = new Date(time);
    const era = options.year && date.getUTCFullYear() <= 0 ? { era: 'short' as const } : {};

    return date.toLocaleString(formats(), { ...options, ...era, timeZone: 'UTC' });
}

const TWO_YEARS = 2 * 365 * 24 * 60 * 60 * 1000;

/** What a mark on an axis of times says, in UTC. The marks are at round places: years, months, days or hours. */
export function timeTick(time: number, span: number): string {
    const date = new Date(time);
    const isFirst = date.getUTCDate() === 1;
    const said = (options: Intl.DateTimeFormatOptions) => dateInUtc(time, options);

    if (span > TWO_YEARS && (!isFirst || date.getUTCMonth() === 0)) return said({ year: 'numeric' });
    if (time % (24 * 60 * 60 * 1000) !== 0) return said({ hour: '2-digit', minute: '2-digit' });
    if (!isFirst) return said({ day: 'numeric', month: 'short' });

    return said({ month: 'short', year: 'numeric' });
}

/** More marks than this do not fit on a phone. */
const MOST_TICKS = 5;
const MINUTE = 60 * 1000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const SPANS = [
    ...[1, 5, 15, 30].map((minutes) => minutes * MINUTE),
    ...[1, 3, 6, 12].map((hours) => hours * HOUR),
    ...[1, 2, 7].map((days) => days * DAY),
];
const MONTHS = [1, 3, 6, ...[1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000].map((years) => years * 12)];

/** The places to mark on an axis of times. The library would divide the axis into equal parts, at odd hours. */
export function timeTicks(from: number, to: number): number[] {
    for (const span of SPANS) {
        // Weeks are counted from the first day on the axis, or they would start on the Thursday of 1 January 1970.
        const first = span > DAY ? Math.ceil(from / DAY) * DAY : Math.ceil(from / span) * span;
        const count = Math.floor((to - first) / span) + 1;
        if (count <= MOST_TICKS) {
            return count < 2
                ? [...new Set([from, to])]
                : Array.from({ length: count }, (_, index) => first + index * span);
        }
    }

    const monthOf = (time: number) => {
        const date = new Date(time);

        return date.getUTCFullYear() * 12 + date.getUTCMonth();
    };
    for (const months of MONTHS) {
        const ticks: number[] = [];
        for (let month = Math.ceil(monthOf(from) / months) * months; month <= monthOf(to); month += months) {
            // Unlike `Date.UTC`, this does not take the year 50 for 1950.
            const time = new Date(0).setUTCFullYear(Math.floor(month / 12), month % 12, 1);
            if (time >= from) ticks.push(time);
            if (ticks.length > MOST_TICKS) break;
        }
        if (ticks.length <= MOST_TICKS) return ticks;
    }

    return [from, to];
}
