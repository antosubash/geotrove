/** Dates as `<input type="date">` writes them, in the time zone of the person at the screen. */

/** The moment that `date` starts. Empty stays empty. */
export function startOfDay(date: string): string {
    const start = new Date(`${date}T00:00:00`);

    return Number.isNaN(start.getTime()) ? date : start.toISOString();
}

/** The day of a moment, as a date field takes it. */
export function dateField(moment: string | null): string {
    return moment ? today(new Date(moment)) : '';
}

export function tomorrow(now = new Date()): string {
    return today(new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1));
}

/** The moment access ends when someone chooses `date` as the last day. Empty stays empty. */
export function endOfDay(date: string): string {
    const end = new Date(`${date}T23:59:59`);

    return Number.isNaN(end.getTime()) ? date : end.toISOString();
}

export function today(now = new Date()): string {
    const two = (number: number) => String(number).padStart(2, '0');

    return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
