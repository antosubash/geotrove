import { Heading } from '@fluxui-dev/react';
import { useState } from 'react';
import { createPortal } from 'react-dom';

import MapKeys from '@/components/MapKeys';
import PresentationMap from '@/components/PresentationMap';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';

interface Props {
    layers: MapLayer[];
    view: MapVersion['bounds'] | null;
    /** Where the map goes if it fills the window, and `null` until that is there. The legend stays here. */
    stage?: HTMLElement | null;
}

/** The map and its legend, where the reader switches layers for themselves. */
export default function ReadersMap({ layers, view, stage }: Props) {
    const [changes, setChanges] = useState<Record<string, Partial<MapLayer>>>({});
    // A layer that the reader may not see any more is off the map and out of the list, without a word.
    const [ended, setEnded] = useState<string[]>([]);
    const [zoom, setZoom] = useState<number>();
    const shown = layers
        .filter((layer) => !ended.includes(layer.id))
        .map((layer) => ({ ...layer, ...changes[layer.id] }));

    const isStaged = stage !== undefined;
    const map = (
        <PresentationMap
            layers={shown}
            view={view}
            filling={isStaged}
            onZoom={setZoom}
            onLayerEnded={(id) => setEnded((all) => [...all, id])}
        />
    );
    const keys = (
        <MapKeys
            layers={shown}
            zoom={zoom}
            onChange={(id, change) => setChanges((all) => ({ ...all, [id]: { ...all[id], ...change } }))}
        />
    );

    if (!isStaged) {
        return (
            <>
                {map}
                {keys}
            </>
        );
    }

    return (
        <>
            {stage && createPortal(map, stage)}
            {shown.length > 0 && (
                <section className="flex flex-col gap-3">
                    <Heading size="lg" level={2}>
                        {t('Layers')}
                    </Heading>
                    {keys}
                </section>
            )}
        </>
    );
}
