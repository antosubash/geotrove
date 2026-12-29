import { Badge, Card, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import DatasetKindBadge from '@/components/DatasetKindBadge';
import { msg, t } from '@/lib/i18n';

export interface ListedDataset {
    id: string;
    title: string;
    excerpt: string;
    owner: string;
    kind: 'raster' | 'vector' | 'images' | null;
    covers_from: string | null;
    covers_to: string | null;
    /** The person can find it, but has to ask for it. */
    on_request?: boolean;
}

export const KINDS = { raster: msg('Raster'), vector: msg('Vector'), images: msg('Photos') };

export default function DatasetList({
    datasets,
    className = '',
    marked = [],
    onPoint,
}: {
    datasets: ListedDataset[];
    className?: string;
    /** The ids of the datasets whose cards are marked. */
    marked?: string[];
    /** Told which card the mouse or the focus is on, and `null` once it has left. */
    onPoint?: (by: 'mouse' | 'focus', id: string | null) => void;
}) {
    return (
        <ul className={`flex flex-col gap-3 ${className}`}>
            {datasets.map((dataset) => {
                const details = [years(dataset.covers_from, dataset.covers_to), dataset.owner]
                    .filter(Boolean)
                    .join(' · ');

                return (
                    <li key={dataset.id}>
                        <Link
                            href={`/datasets/${dataset.id}`}
                            className="block scroll-my-20"
                            data-dataset={dataset.id}
                            // A finger does not hover: it opens the card or scrolls past it.
                            onPointerEnter={(event) => event.pointerType === 'mouse' && onPoint?.('mouse', dataset.id)}
                            onPointerLeave={(event) => event.pointerType === 'mouse' && onPoint?.('mouse', null)}
                            onFocus={() => onPoint?.('focus', dataset.id)}
                            onBlur={() => onPoint?.('focus', null)}
                        >
                            <Card
                                size="sm"
                                className={`hover:bg-zinc-50 dark:hover:bg-zinc-700 ${marked.includes(dataset.id) ? 'ring-2 ring-orange-600' : ''}`}
                            >
                                <Heading className="wrap-anywhere">{dataset.title}</Heading>
                                {dataset.excerpt && <Text className="mt-1 wrap-anywhere">{dataset.excerpt}</Text>}
                                <div className="mt-2 flex flex-wrap items-center gap-2">
                                    {dataset.kind && <DatasetKindBadge kind={dataset.kind} />}
                                    {dataset.on_request && <Badge size="sm">{t('On request')}</Badge>}
                                    {details && <Text className="wrap-anywhere">{details}</Text>}
                                </div>
                            </Card>
                        </Link>
                    </li>
                );
            })}
        </ul>
    );
}

/** "1990–1999", "from 2010", "until 1980" or nothing. */
function years(from: string | null, to: string | null): string | null {
    const [first, last] = [from?.slice(0, 4), to?.slice(0, 4)];
    if (first && last) {
        return first === last ? first : `${first}–${last}`;
    }

    return first ? t('from :year', { year: first }) : last ? t('until :year', { year: last }) : null;
}
