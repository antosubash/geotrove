import { formats } from '@/lib/i18n';

/** The day of a moment, as people write it where the browser is. */
export function day(moment: string): string {
    return new Date(moment).toLocaleDateString(formats(), { dateStyle: 'medium' });
}

/** The day and the time of a moment, as people write them where the browser is. */
export function dayAndTime(moment: string): string {
    return new Date(moment).toLocaleString(formats(), { dateStyle: 'medium', timeStyle: 'short' });
}
