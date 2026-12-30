/** The datasets of a map in the draft of its author, the top one first. */

import { Checkbox, Heading, Input, Text } from '@/components/ui';

import EditorLayerParts from '@/components/EditorLayerParts';
import LayerColours from '@/components/LayerColours';
import NewerVersion from '@/components/NewerVersion';
import SortableCard, { useDragOrder } from '@/components/SortableCard';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { moved, type Newer, type Offer } from '@/lib/map-draft';
import { whyMissing, type ContentLayer, type Source } from '@/lib/presentation';

type EditorLayersProps = {
    /** From bottom to top, as the draft holds them. */
    layers: ContentLayer[];
    sources: Source[];
    /** By version. A layer has its choices once its version is here. */
    maps: Record<string, MapVersion>;
    keyOf: (id: string) => string;
    valuesInView: (key: string, sourceLayer: string) => (column: string) => string[];
    onChange: (update: (layers: ContentLayer[]) => ContentLayer[]) => void;
    /** By the id of a layer. */
    newer: Record<string, Newer>;
    onTake: (id: string, offer: Offer) => void;
    /** The offers do not fit the draft yet. */
    stale: boolean;
};

export default function EditorLayers({
    layers,
    sources,
    maps,
    keyOf,
    valuesInView,
    onChange,
    newer,
    onTake,
    stale,
}: EditorLayersProps) {
    const drag = useDragOrder((from, to) => onChange((all) => moved(all, from, to)));

    const set = (id: string, change: Partial<ContentLayer>) =>
        onChange((all) => all.map((layer) => (keyOf(layer.id) === id ? { ...layer, ...change } : layer)));

    return (
        <section className="flex flex-col gap-3">
            <Heading size="lg" level={2}>
                {t('Datasets')}
            </Heading>
            {layers.length === 0 && <Text>{t('The map has no dataset yet.')}</Text>}
            <ul className="flex flex-col gap-3" aria-label={t('Layers')}>
                {layers
                    .map((layer, index) => ({ layer, index }))
                    .reverse()
                    .map(({ layer, index }) => {
                        const key = keyOf(layer.id);
                        const source = sources.find((one) => one.version_id === layer.version_id);
                        const name = layer.title || source?.title || t('Dataset');

                        return (
                            <SortableCard
                                key={key}
                                name={name}
                                drag={drag}
                                index={index}
                                // The list shows the top layer, which is the last one, first.
                                up={index + 1}
                                down={index - 1}
                                count={layers.length}
                                onRemove={() => onChange((all) => all.filter((one) => keyOf(one.id) !== key))}
                            >
                                {!source && (
                                    <Text>
                                        {t(
                                            whyMissing({
                                                titles: [],
                                                dataset: null,
                                                is_held_back: false,
                                                is_photo: false,
                                                is_licence_closed: false,
                                            }),
                                        )}
                                    </Text>
                                )}
                                {newer[layer.id]?.from === layer.version_id && (
                                    <NewerVersion
                                        offer={newer[layer.id]}
                                        name={name}
                                        stale={stale}
                                        onTake={(offer) => onTake(layer.id, offer)}
                                    />
                                )}
                                <Input
                                    label={t('Name on the map')}
                                    placeholder={source?.title}
                                    maxLength={255}
                                    value={layer.title ?? ''}
                                    onChange={(event) => set(key, { title: event.target.value || null })}
                                />
                                {maps[layer.version_id] && (
                                    <EditorLayerParts
                                        map={maps[layer.version_id]}
                                        layer={layer}
                                        onChange={(change) => set(key, change)}
                                    />
                                )}
                                {maps[layer.version_id] && (
                                    <LayerColours
                                        map={maps[layer.version_id]}
                                        layer={layer}
                                        name={name}
                                        valuesInView={(sourceLayer) => valuesInView(key, sourceLayer)}
                                        onChange={(style) => set(key, { style })}
                                    />
                                )}
                                <label className="flex flex-col gap-1 text-sm font-medium text-zinc-800 dark:text-zinc-100">
                                    <span className="flex justify-between">
                                        {t('Layer opacity')}
                                        <span className="tabular-nums text-zinc-500 dark:text-zinc-300">
                                            {Math.round(layer.opacity * 100)}%
                                        </span>
                                    </span>
                                    <input
                                        type="range"
                                        min={0}
                                        max={100}
                                        step={5}
                                        value={Math.round(layer.opacity * 100)}
                                        onChange={(event) => set(key, { opacity: Number(event.target.value) / 100 })}
                                        className="h-6 w-full cursor-pointer accent-zinc-900 dark:accent-white"
                                    />
                                </label>
                                <Checkbox
                                    label={
                                        <span className="flex min-h-6 items-center">
                                            {t('Switched on when the map opens')}
                                        </span>
                                    }
                                    checked={layer.shown}
                                    onCheckedChange={(shown) => set(key, { shown })}
                                />
                            </SortableCard>
                        );
                    })}
            </ul>
        </section>
    );
}
