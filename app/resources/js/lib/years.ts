import { t } from '@/lib/i18n';

/** "1990–1999", "from 2010", "until 1980" or nothing, from dates such as "1990-01-01". */
export function years(from: string | null, to: string | null): string | null {
    const [first, last] = [from?.slice(0, 4), to?.slice(0, 4)];
    if (first && last) {
        return first === last ? first : `${first}–${last}`;
    }

    return first ? t('from :year', { year: first }) : last ? t('until :year', { year: last }) : null;
}
