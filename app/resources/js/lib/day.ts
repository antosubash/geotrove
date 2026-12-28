import { formats } from '@/lib/i18n';

/** The day of a moment, as people write it where the browser is. */
export function day(moment: string): string {
    return new Date(moment).toLocaleDateString(formats(), { dateStyle: 'medium' });
}

/** A day without a time, such as `2026-12-28`, which no time zone may move. */
export function calendarDay(date: string): string {
    return new Date(date).toLocaleDateString(formats(), { dateStyle: 'medium', timeZone: 'UTC' });
}

/** The day and the time of a moment, as people write them where the browser is. */
export function dayAndTime(moment: string): string {
    return new Date(moment).toLocaleString(formats(), { dateStyle: 'medium', timeStyle: 'short' });
}
