import { day } from './day';

/** When someone's access ends, or that it has. */
export function until(expiresAt: string): string {
    return isOver(expiresAt) ? `Access ended on ${day(expiresAt)}` : `Until ${day(expiresAt)}`;
}

export function isOver(moment: string): boolean {
    return new Date(moment).getTime() <= Date.now();
}
