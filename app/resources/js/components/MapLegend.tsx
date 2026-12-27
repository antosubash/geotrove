import { Text } from '@fluxui-dev/react';

import type { MapVersion } from '@/lib/dataset-map';
import { layerColour } from '@/lib/layer-colour';
import { layerStyle, legendOf, type ClassStyle, type Style } from '@/lib/style';

/** The colours of the classes of a raster. */
export function ClassLegend({ classes }: { classes: ClassStyle[] }) {
    return (
        <Entries
            entries={classes.map((entry) => ({ colour: entry.colour, text: entry.label || String(entry.value) }))}
        />
    );
}

/** The colour of each layer of a vector file, or of each value that colours it. */
export function LayerLegend({ layers, style }: { layers: MapVersion['layers']; style: Style | null }) {
    return (
        <div className="flex flex-col gap-2">
            {layers.map((layer, index) => {
                const saved = layerStyle(style, layer.name);
                const entries = legendOf(saved, layerColour(index));

                return entries.length > 0 ? (
                    <div key={layer.name} className="flex flex-col gap-1">
                        <Text className="font-medium wrap-anywhere">
                            {layer.name} by {saved!.by}
                        </Text>
                        <Entries entries={entries} />
                    </div>
                ) : (
                    <Entries
                        key={layer.name}
                        entries={[{ colour: saved?.colour ?? layerColour(index), text: layer.name }]}
                    />
                );
            })}
        </div>
    );
}

function Entries({ entries }: { entries: { colour: string; text: string }[] }) {
    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {entries.map((entry, index) => (
                <li key={index} className="flex min-w-0 items-center gap-2">
                    <span
                        className="size-3 shrink-0 rounded-full border border-zinc-300 dark:border-zinc-600"
                        style={{ background: entry.colour }}
                    />
                    <Text className="wrap-anywhere">{entry.text}</Text>
                </li>
            ))}
        </ul>
    );
}
