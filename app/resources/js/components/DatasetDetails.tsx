import { Link } from '@fluxui-dev/react';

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
        return `${from} to ${to}`;
    }

    return from ? `From ${from}` : to && `Until ${to}`;
}

export default function DatasetDetails({ details }: { details: Details }) {
    const { keywords, authors, source_url: url, source_doi: doi } = details;
    const covers = period(details.covers_from, details.covers_to);

    const rows = [
        // Names may be written as "Lovelace, Ada".
        ['Authors', authors.join('; ')],
        ['Time covered', covers],
        ['Keywords', keywords.join(', ')],
        ['Source', url && <Link href={url}>{url}</Link>],
        // A DOI may hold characters that would end the address early.
        ['DOI', doi && <Link href={`https://doi.org/${encodeURIComponent(doi).replaceAll('%2F', '/')}`}>{doi}</Link>],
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
