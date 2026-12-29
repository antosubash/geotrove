import { useState } from 'react';

import MapKeys from '@/components/MapKeys';
import PresentationMap from '@/components/PresentationMap';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';

/** The map and its legend, where the reader switches layers for themselves. */
export default function ReadersMap({ layers, view }: { layers: MapLayer[]; view: MapVersion['bounds'] | null }) {
    const [changes, setChanges] = useState<Record<string, Partial<MapLayer>>>({});
    // A layer that the reader may not see any more is off the map and out of the list, without a word.
    const [ended, setEnded] = useState<string[]>([]);
    const [zoom, setZoom] = useState<number>();
    const shown = layers
        .filter((layer) => !ended.includes(layer.id))
        .map((layer) => ({ ...layer, ...changes[layer.id] }));

    return (
        <>
            <PresentationMap
                layers={shown}
                view={view}
                onZoom={setZoom}
                onLayerEnded={(id) => setEnded((all) => [...all, id])}
            />
            <MapKeys
                layers={shown}
                zoom={zoom}
                onChange={(id, change) => setChanges((all) => ({ ...all, [id]: { ...all[id], ...change } }))}
            />
        </>
    );
}
