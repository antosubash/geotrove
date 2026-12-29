/** The legend of a map with several datasets, with a switch for each layer. */

import { Checkbox, Text } from '@fluxui-dev/react';

import { Scale } from '@/components/DatasetMap';
import { ClassLegend, LayerLegend } from '@/components/MapLegend';
import type { MapLayer } from '@/lib/dataset-map';
import { formats, t } from '@/lib/i18n';
import { missingShapes } from '@/lib/missing-shapes';

type MapKeysProps = {
    /** From bottom to top, as on the map. The list starts with the top one. */
    layers: MapLayer[];
    zoom: number | undefined;
    onChange: (id: string, change: Pick<MapLayer, 'shown'> | Pick<MapLayer, 'off'>) => void;
};

export default function MapKeys({ layers, zoom, onChange }: MapKeysProps) {
    if (layers.length === 0) return null;

    return (
        <ul className="flex flex-col gap-4" aria-label={t('Layers')}>
            {[...layers].reverse().map((layer) => (
                <li key={layer.id} className="flex flex-col gap-2">
                    {/* A row high enough for a finger. */}
                    <Checkbox
                        label={<span className="flex min-h-6 items-center wrap-anywhere">{layer.title}</span>}
                        checked={layer.shown !== false}
                        onCheckedChange={(shown) => onChange(layer.id, { shown })}
                    />
                    {layer.shown !== false && (
                        <div className="flex flex-col gap-2 ps-7">
                            <Key layer={layer} zoom={zoom} onChange={(off) => onChange(layer.id, { off })} />
                        </div>
                    )}
                </li>
            ))}
        </ul>
    );
}

/** A value of a file without the noise of its last digits. */
const readable = (value: number) => value.toLocaleString(formats(), { maximumSignificantDigits: 6 });

/** What the colours of one layer mean. A raster in its own colours needs no word. */
function Key({
    layer: { version, off = [] },
    zoom,
    onChange,
}: {
    layer: MapLayer;
    zoom: number | undefined;
    onChange: (off: string[]) => void;
}) {
    const { style, range, series, at } = version;
    const variable = series && at ? series[at.variable] : undefined;
    const shownLayers = version.layers.map((one) => (off.includes(one.name) ? { ...one, too_small: 0 } : one));

    return (
        <>
            {variable && (
                <Text className="wrap-anywhere">
                    {[variable.title, variable.unit, variable.times[at!.step]].filter(Boolean).join(', ')}
                </Text>
            )}
            {style?.type === 'classes' && <ClassLegend classes={style.classes} />}
            {version.kind === 'raster' && style?.type !== 'classes' && range && (
                <Scale
                    min={readable(style?.type === 'ramp' ? style.min : range.min)}
                    max={readable(style?.type === 'ramp' ? style.max : range.max)}
                    ramp={version.ramp ? (style?.type === 'ramp' ? style.ramp : 'viridis') : null}
                />
            )}
            {version.kind === 'vector' && (
                <LayerLegend
                    layers={version.layers}
                    style={style}
                    hidden={off}
                    onToggle={(name, shown) => onChange(shown ? off.filter((one) => one !== name) : [...off, name])}
                />
            )}
            {version.kind === 'vector' &&
                zoom !== undefined &&
                missingShapes({ ...version, layers: shownLayers }, zoom).map((note) => <Text key={note}>{note}</Text>)}
        </>
    );
}
