/** The day of a moment, as people write it where the browser is. */
export function day(moment: string): string {
    return new Date(moment).toLocaleDateString(undefined, { dateStyle: 'medium' });
}
