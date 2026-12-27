/** A moment as a day, in the language and time zone of the person at the screen. */
export function day(moment: string): string {
    return new Date(moment).toLocaleDateString(undefined, { dateStyle: 'medium' });
}
