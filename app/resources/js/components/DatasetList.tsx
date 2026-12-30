import { Badge, Heading, Text } from '@/components/ui';
import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';

import type { DatasetKind } from '@/components/DatasetKindBadge';
import MapPicture from '@/components/MapPicture';
import { msg, t } from '@/lib/i18n';
import { years } from '@/lib/years';

export interface ListedDataset {
    id: string;
    title: string;
    excerpt: string;
    owner: string;
    kind: DatasetKind | null;
    covers_from: string | null;
    covers_to: string | null;
    /** The address of a small picture of its map, for those who can open it. */
    picture: string | null;
    /** The person can find it, but has to ask for it. */
    on_request: boolean;
}

export const KINDS = { raster: msg('Raster'), vector: msg('Vector'), images: msg('Photos'), table: msg('Table') };

export default function DatasetList<Listed extends ListedDataset>({
    datasets,
    className = '',
    marked = [],
    onPoint,
    whose = (dataset) => dataset.owner,
    badges,
}: {
    datasets: Listed[];
    className?: string;
    /** The ids of the datasets whose rows are marked. */
    marked?: string[];
    /** Told which row the mouse or the focus is on, and `null` once it has left. */
    onPoint?: (by: 'mouse' | 'focus', id: string | null) => void;
    /** What the row says about the owner, if not only the name. */
    whose?: (dataset: Listed) => string;
    /** What else the row says about a dataset. */
    badges?: (dataset: Listed) => ReactNode;
}) {
    return (
        // The rows reach out, so that their pictures stand in line with the text around the list.
        <ul className={`-mx-2 flex flex-col gap-1 ${className}`}>
            {datasets.map((dataset) => (
                <li key={dataset.id}>
                    <Link
                        href={`/datasets/${dataset.id}`}
                        className={`flex scroll-my-20 items-center gap-3 rounded-xl p-2 hover:bg-zinc-100 dark:hover:bg-zinc-700 ${marked.includes(dataset.id) ? 'bg-zinc-50 ring-2 ring-orange-600 dark:bg-zinc-700/50' : ''}`}
                        data-dataset={dataset.id}
                        // A finger does not hover: it opens the row or scrolls past it.
                        onPointerEnter={(event) => event.pointerType === 'mouse' && onPoint?.('mouse', dataset.id)}
                        onPointerLeave={(event) => event.pointerType === 'mouse' && onPoint?.('mouse', null)}
                        onFocus={() => onPoint?.('focus', dataset.id)}
                        onBlur={() => onPoint?.('focus', null)}
                    >
                        <MapPicture
                            key={dataset.picture}
                            src={dataset.picture}
                            kind={dataset.kind}
                            className="size-16 shrink-0 rounded-lg"
                        />
                        <div className="min-w-0 grow">
                            <Heading className="wrap-anywhere">{dataset.title}</Heading>
                            <Text className="wrap-anywhere">
                                {[
                                    dataset.kind && t(KINDS[dataset.kind]),
                                    years(dataset.covers_from, dataset.covers_to),
                                    whose(dataset),
                                ]
                                    .filter(Boolean)
                                    .join(' · ')}
                            </Text>
                            {dataset.on_request && (
                                <Badge size="sm" className="mt-1">
                                    {t('On request')}
                                </Badge>
                            )}
                            {badges?.(dataset)}
                        </div>
                    </Link>
                </li>
            ))}
        </ul>
    );
}

/** The same as tiles, of which a picture is the largest part. */
export function DatasetTiles({ datasets }: { datasets: ListedDataset[] }) {
    return (
        <ul className="grid grid-cols-3 gap-3">
            {datasets.map((dataset) => (
                <li key={dataset.id}>
                    <Link href={`/datasets/${dataset.id}`} className="group flex flex-col gap-1.5 rounded-xl">
                        <MapPicture
                            key={dataset.picture}
                            src={dataset.picture}
                            kind={dataset.kind}
                            className="aspect-square w-full rounded-xl"
                        />
                        <span className="line-clamp-3 text-xs font-medium wrap-anywhere text-zinc-800 group-hover:underline sm:text-sm dark:text-white">
                            {dataset.title}
                        </span>
                    </Link>
                </li>
            ))}
        </ul>
    );
}
