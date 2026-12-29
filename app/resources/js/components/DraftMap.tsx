/** The map of a draft, with its layers, the view that it opens with, and more datasets to add. */

import { Button, Text } from '@fluxui-dev/react';
import { useEffect, useRef, useState } from 'react';

import AddDataset from '@/components/AddDataset';
import EditorLayers from '@/components/EditorLayers';
import PresentationMap, { type DrawnMap } from '@/components/PresentationMap';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { layerFor, readingOf, takeVersion, viewOf, type Draft, type Offer, type Saving } from '@/lib/map-draft';
import { mapLayers, type Source } from '@/lib/presentation';
import { columnValues } from '@/lib/style';
import { useLatestReload } from '@/lib/use-latest-reload';

/** As the server has it. */
const MOST_LAYERS = 10;

type DraftMapProps = {
    content: Draft;
    state: Saving['state'];
    change: (update: (content: Draft) => Draft) => void;
    /** What the page calls a layer, as `useDraft` gives it. */
    keyOf: (id: string) => string;
    /** The datasets of the draft that the author may open. */
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** By the id of a layer. */
    newer?: Record<string, Offer>;
    /** Only after the page asked for them. */
    choices?: Source[];
    /** Gets the map once it is there, for an editor that reads its view. */
    onMap?: (map: DrawnMap) => void;
};

export default function DraftMap(props: DraftMapProps) {
    const { content, state, change, keyOf, sources, maps, newer, choices, onMap } = props;

    // Datasets that were added since the page came, which the map does not have yet.
    const [added, setAdded] = useState<Source[]>([]);
    const known = [...sources, ...added.filter((one) => !sources.some((s) => s.version_id === one.version_id))];
    const reload = useLatestReload();
    // Asked again after each save while one is missing, so that a lost request or a removed and added layer comes back.
    const missing = content.layers.map((layer) => layer.version_id).filter((version) => !maps[version]);
    useEffect(() => {
        if (state === 'saved' && missing.length > 0) reload({ only: ['sources', 'maps'] });
    }, [state, missing.join()]);

    // An offer is worked out from the draft as it was saved, so a later change makes it stale until it is asked again.
    const reading = readingOf(content.layers);
    // Nothing at first: a page that comes back from the history can hold offers that are older than its draft.
    const [offeredFor, setOfferedFor] = useState<string>();
    const reloadOffers = useLatestReload();
    useEffect(() => {
        // Only the editor of a map offers newer versions.
        if (newer && state === 'saved' && reading !== offeredFor) {
            reloadOffers({ only: ['newer'], onSuccess: () => setOfferedFor(reading) });
        }
    }, [state, reading, offeredFor]);

    const map = useRef<DrawnMap>(undefined);
    const [ready, setReady] = useState(false);
    // Comes with the map, which only pages with one download.
    const library = useRef<typeof import('@/lib/dataset-map')>(undefined);
    // A new dataset is brought into view, once the map has it.
    const [show, setShow] = useState<string>();
    useEffect(() => {
        const found = show ? maps[show] : undefined;
        if (!found || !map.current) return;
        const [west, south, east, north] = found.bounds;
        map.current.fitBounds(
            [
                [west, south],
                [east, north],
            ],
            { padding: 24, maxZoom: Math.max(4, found.maxzoom) },
        );
        setShow(undefined);
    }, [show, maps, ready]);

    const layers = content.layers.map((layer) => ({ ...layer, id: keyOf(layer.id) }));
    const [ended, setEnded] = useState<string[]>([]);

    return (
        <>
            <PresentationMap
                layers={mapLayers(layers, maps, known).filter((layer) => !ended.includes(layer.id))}
                view={content.view}
                onMap={(drawn) => {
                    map.current = drawn;
                    void import('@/lib/dataset-map').then((loaded) => (library.current = loaded));
                    setReady(true);
                    onMap?.(drawn);
                }}
                onLayerEnded={(layer) => setEnded((all) => [...all, layer])}
            />
            <div className="flex flex-wrap items-center gap-3">
                <Button
                    disabled={!ready}
                    onClick={() => {
                        const bounds = map.current!.getBounds();
                        const view = viewOf([bounds.getWest(), bounds.getSouth(), bounds.getEast(), bounds.getNorth()]);
                        change((draft) => ({ ...draft, view }));
                    }}
                >
                    {t('Open the map with this view')}
                </Button>
                {content.view && (
                    <Button variant="ghost" onClick={() => change((draft) => ({ ...draft, view: null }))}>
                        {t('Open with all datasets')}
                    </Button>
                )}
                <Text>
                    {content.view
                        ? t('The map opens with the view that you chose.')
                        : t('The map opens with all its datasets.')}
                </Text>
            </div>

            <EditorLayers
                layers={content.layers}
                sources={known}
                maps={maps}
                keyOf={keyOf}
                newer={newer ?? {}}
                stale={reading !== offeredFor}
                onTake={(id, offer) => {
                    setAdded((all) => [...all, offer.source]);
                    change((draft) => takeVersion(draft, id, offer));
                }}
                valuesInView={(key, sourceLayer) => (column) =>
                    columnValues(
                        map.current && library.current ? library.current.shapesOf(map.current, key, sourceLayer) : [],
                        column,
                    )
                }
                onChange={(update) => change((draft) => ({ ...draft, layers: update(draft.layers) }))}
            />
            {content.layers.length >= MOST_LAYERS ? (
                <Text>{t('A map has at most :most datasets.', { most: MOST_LAYERS })}</Text>
            ) : (
                <AddDataset
                    choices={choices}
                    onAdd={(source) => {
                        setAdded((all) => [...all, source]);
                        setShow(source.version_id);
                        change((draft) => ({ ...draft, layers: [...draft.layers, layerFor(source)] }));
                    }}
                />
            )}
        </>
    );
}
