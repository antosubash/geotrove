import { Button, Callout, Heading, Text } from '@fluxui-dev/react';
import { XMarkIcon } from '@fluxui-dev/react/icons';
import { Link } from '@inertiajs/react';
import { useEffect, useEffectEvent, useRef, useState } from 'react';

import NeedsTwoStep from '@/components/NeedsTwoStep';
import { isBesideMap } from '@/lib/beside-map';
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
            map = library.createCatalogMap(
                element.current,
                outlines,
                new URLSearchParams(query).get('bbox'),
                clearOf(element.current),
                (found) => pick(found),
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

    if (failed) {
        return (
            <div className="grid h-full place-items-center p-6">
                {failed === 'two-step' ? (
                    <NeedsTwoStep />
                ) : (
                    <Callout variant="warning" heading={t('The map cannot be shown')} />
                )}
            </div>
        );
    }

    return (
        <div className="relative h-full">
            <div ref={element} role="region" aria-label={t('Map of dataset outlines')} className="size-full" />
            {/* Above the sheet of a phone, and beside the buttons of the map. */}
            <div className="pointer-events-none absolute right-17 bottom-9 left-3 flex flex-col items-start gap-2 *:pointer-events-auto lg:right-auto lg:bottom-4 lg:left-4 lg:w-88">
                {shown && shown.outlines === 500 && shown.total > 500 && (
                    <Text className="rounded-lg bg-white px-3 py-2 shadow-md dark:bg-zinc-800">
                        {t('The map shows at most 500 outlines. Narrow the search to see others.')}
                    </Text>
                )}
                <Button
                    // A phone has no room for both.
                    className={`h-11 shadow-md ${picked.length > 0 ? 'max-lg:hidden' : ''}`}
                    disabled={!drawn}
                    onClick={() => drawn && onArea(drawn.area())}
                >
                    {t('Search this map area')}
                </Button>
                <div role="status" className="w-full">
                    {picked.length > 0 && (
                        <Picked
                            datasets={picked}
                            onClose={() => {
                                pick([]);
                                // The button goes with the card, so the keyboard goes back to the map.
                                drawn?.focus();
                            }}
                        />
                    )}
                </div>
            </div>
        </div>
    );
}

/** What lies at the place that was chosen: one dataset with its description, or several by name. */
function Picked({ datasets, onClose }: { datasets: Found[]; onClose: () => void }) {
    const only = datasets.length === 1 ? datasets[0] : undefined;

    return (
        <section
            aria-label={t('Datasets at this place')}
            className="relative max-h-[30svh] overflow-y-auto rounded-xl bg-white p-4 pe-12 shadow-lg dark:bg-zinc-800"
        >
            <Button
                size="sm"
                variant="ghost"
                icon={XMarkIcon}
                aria-label={t('Close')}
                className="absolute top-1 right-1 size-11"
                onClick={onClose}
            />
            {only ? (
                <>
                    <Heading className="wrap-anywhere">{only.title}</Heading>
                    {only.excerpt && <Text className="mt-1 line-clamp-3 wrap-anywhere">{only.excerpt}</Text>}
                    <Button href={`/datasets/${only.id}`} variant="primary" className="mt-3">
                        {t('Open')}
                    </Button>
                </>
            ) : (
                <ul className="flex flex-col">
                    {datasets.map((dataset) => (
                        <li key={dataset.id}>
                            <Link
                                href={`/datasets/${dataset.id}`}
                                className="block py-1.5 text-sm font-medium wrap-anywhere text-zinc-800 underline dark:text-white"
                            >
                                {dataset.title}
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </section>
    );
}

/** What lies over the edges of the map: on a phone the search over the upper one, and the list over the lower. */
function clearOf(element: HTMLElement) {
    return isBesideMap() || element.clientHeight < 400
        ? // Held sideways, a phone has no room to spare.
          { top: 40, right: 40, bottom: 40, left: 40 }
        : { top: 130, right: 24, bottom: 48, left: 24 };
}
