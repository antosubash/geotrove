/** Dates as `<input type="date">` writes them, in the time zone of the person at the screen. */

/** The moment access ends when someone chooses `date` as the last day. Empty stays empty. */
export function endOfDay(date: string): string {
    const end = new Date(`${date}T23:59:59`);

    return Number.isNaN(end.getTime()) ? date : end.toISOString();
}

export function today(now = new Date()): string {
    const two = (number: number) => String(number).padStart(2, '0');

    return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}
