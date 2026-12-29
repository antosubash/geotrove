import { Button, Callout, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';
import { useEffect, useEffectEvent, useRef, useState } from 'react';

import NeedsTwoStep from '@/components/NeedsTwoStep';
import { t } from '@/lib/i18n';
import type { Found } from '@/lib/catalog-map';

type Drawn = ReturnType<typeof import('@/lib/catalog-map').createCatalogMap>;

/** Give it the query as its `key`, so that other filters start a new map. */
export default function CatalogMap({
    query,
    highlighted,
    onPick,
    onArea,
}: {
    query: string;
    /** The datasets whose outlines are marked. */
    highlighted: string[];
    /** Told which datasets are at the place that was chosen on the map. */
    onPick: (found: Found[]) => void;
    onArea: (bbox: string) => void;
}) {
    const element = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<Drawn>();
    const [failed, setFailed] = useState<'two-step' | 'other' | null>(null);
    const [picked, setPicked] = useState<Found[]>([]);
    const [shown, setShown] = useState<{ outlines: number; total: number }>();

    const pick = useEffectEvent((found: Found[]) => {
        setPicked(found);
        onPick(found);
    });

    useEffect(() => drawn?.highlight(highlighted), [drawn, highlighted]);

    useEffect(() => {
        const left = new AbortController();
        let map: Drawn | undefined;
        const open = async () => {
            const [library, response] = await Promise.all([
                import('@/lib/catalog-map'),
                fetch(`/catalog/outlines?${query}`, {
                    headers: { Accept: 'application/json' },
                    signal: left.signal,
                }),
            ]);
            if (response.status === 403) {
                setFailed('two-step');
                return;
            }
            if (!response.ok) {
                throw new Error(`The outlines could not be loaded: ${response.status}`);
            }
            const outlines = await response.json();
            if (left.signal.aborted || !element.current) {
                return;
            }
            map = library.createCatalogMap(element.current, outlines, new URLSearchParams(query).get('bbox'), (found) =>
                pick(found),
            );
            setDrawn(map);
            setShown({ outlines: outlines.features.length, total: outlines.total });
        };
        open().catch((error: unknown) => {
            if (!left.signal.aborted) {
                reportError(error);
                setFailed('other');
            }
        });

        return () => {
            left.abort();
            map?.remove();
        };
    }, [query]);

    if (failed === 'two-step') {
        return (
            <div className="mt-6">
                <NeedsTwoStep />
            </div>
        );
    }
    if (failed) {
        return <Callout variant="warning" heading={t('The map cannot be shown')} className="mt-6" />;
    }

    return (
        <div className="mt-6 flex flex-col gap-3">
            <div
                ref={element}
                role="region"
                aria-label={t('Map of dataset outlines')}
                className="h-[40dvh] min-h-64 w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700"
            />
            <div className="flex flex-wrap items-center gap-3">
                <Button size="sm" disabled={!drawn} onClick={() => drawn && onArea(drawn.area())}>
                    {t('Search this map area')}
                </Button>
                {shown && shown.outlines === 500 && shown.total > 500 && (
                    <Text>{t('The map shows at most 500 outlines. Narrow the search to see others.')}</Text>
                )}
            </div>
            {picked.length > 0 && (
                <ul className="flex flex-col gap-1" aria-label={t('Datasets at this place')}>
                    {picked.map((dataset) => (
                        <li key={dataset.id}>
                            <Link href={`/datasets/${dataset.id}`} className="underline wrap-anywhere">
                                <Text>{dataset.title}</Text>
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}
