/** The datasets of a map in the draft of its author, the top one first. */

import { Bars2Icon, ChevronDownIcon, ChevronUpIcon, TrashIcon } from '@heroicons/react/16/solid';
import { Button, Card, Checkbox, Heading, Input, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import EditorLayerParts from '@/components/EditorLayerParts';
import LayerColours from '@/components/LayerColours';
import NewerVersion from '@/components/NewerVersion';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { moved, type Offer } from '@/lib/map-draft';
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
    newer: Record<string, Offer>;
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
    const [dragged, setDragged] = useState<number>();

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
                            <li
                                key={key}
                                onDragOver={(event) => dragged !== undefined && event.preventDefault()}
                                onDrop={(event) => {
                                    event.preventDefault();
                                    if (dragged !== undefined) onChange((all) => moved(all, dragged, index));
                                    setDragged(undefined);
                                }}
                            >
                                <Card size="sm" className="flex flex-col gap-3">
                                    <div className="flex items-center gap-2">
                                        {/* For a mouse. Fingers and keys have the arrows. */}
                                        <span
                                            aria-hidden="true"
                                            draggable
                                            onDragStart={(event) => {
                                                event.dataTransfer.setData('text/plain', name);
                                                setDragged(index);
                                            }}
                                            onDragEnd={() => setDragged(undefined)}
                                            className="hidden cursor-grab p-1 text-zinc-400 pointer-fine:block"
                                        >
                                            <Bars2Icon className="size-4" />
                                        </span>
                                        <Heading level={3} className="min-w-0 flex-1 wrap-anywhere">
                                            {name}
                                        </Heading>
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={ChevronUpIcon}
                                            aria-label={t('Move :title up', { title: name })}
                                            disabled={index === layers.length - 1}
                                            onClick={() => onChange((all) => moved(all, index, index + 1))}
                                        />
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={ChevronDownIcon}
                                            aria-label={t('Move :title down', { title: name })}
                                            disabled={index === 0}
                                            onClick={() => onChange((all) => moved(all, index, index - 1))}
                                        />
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={TrashIcon}
                                            aria-label={t('Remove :title', { title: name })}
                                            onClick={() =>
                                                onChange((all) => all.filter((one) => keyOf(one.id) !== key))
                                            }
                                        />
                                    </div>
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
                                            onTake={() => onTake(layer.id, newer[layer.id])}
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
                                            onChange={(event) =>
                                                set(key, { opacity: Number(event.target.value) / 100 })
                                            }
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
                                </Card>
                            </li>
                        );
                    })}
            </ul>
        </section>
    );
}
