import { day } from './day';
import { t } from './i18n';

/** When someone's access ends, or that it has. */
export function until(expiresAt: string): string {
    return isOver(expiresAt)
        ? t('Access ended on :date', { date: day(expiresAt) })
        : t('Until :date', { date: day(expiresAt) });
}

export function isOver(moment: string): boolean {
    return new Date(moment).getTime() <= Date.now();
}
