import { Link } from '@fluxui-dev/react';

import { authorName } from '@/lib/stored';
import { calendarDay } from '@/lib/day';
import { doiAddress } from '@/lib/cite';
import { t } from '@/lib/i18n';

export interface Details {
    keywords: string[];
    authors: string[];
    covers_from: string | null;
    covers_to: string | null;
    source_url: string | null;
    source_doi: string | null;
}

function period(from: string | null, to: string | null) {
    if (from && to) {
        return t(':from to :to', { from: calendarDay(from), to: calendarDay(to) });
    }

    return from ? t('From :date', { date: calendarDay(from) }) : to && t('Until :date', { date: calendarDay(to) });
}

export default function DatasetDetails({ details }: { details: Details }) {
    const { keywords, authors, source_url: url, source_doi: doi } = details;
    const covers = period(details.covers_from, details.covers_to);

    const rows = [
        // Names may be written as "Lovelace, Ada".
        [t('Authors'), authors.map(authorName).join('; ')],
        [t('Time covered'), covers],
        [t('Keywords'), keywords.join(', ')],
        [t('Source'), url && <Link href={url}>{url}</Link>],
        ['DOI', doi && <Link href={doiAddress(doi)}>{doi}</Link>],
    ].filter(([, value]) => value);

    if (rows.length === 0) {
        return null;
    }

    return (
        <dl className="grid gap-x-6 text-sm sm:grid-cols-[max-content_1fr] sm:gap-y-1">
            {rows.map(([name, value]) => (
                <div key={name as string} className="contents">
                    <dt className="font-medium text-zinc-800 dark:text-white">{name}</dt>
                    <dd className="mb-2 min-w-0 wrap-anywhere text-zinc-500 sm:mb-0 dark:text-white/70">{value}</dd>
                </div>
            ))}
        </dl>
    );
}
