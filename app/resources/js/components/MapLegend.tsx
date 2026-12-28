import { Checkbox, Text } from '@fluxui-dev/react';

import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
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

type LayerLegendProps = {
    layers: MapVersion['layers'];
    style: Style | null;
    /** The names of the layers that are switched off. */
    hidden: string[];
    onToggle: (name: string, shown: boolean) => void;
};

/**
 * The colour of each layer of a vector file, or of each value that colours it. Where there are several layers,
 * each has a box that takes it off the map.
 */
export function LayerLegend({ layers, style, hidden, onToggle }: LayerLegendProps) {
    const several = layers.length > 1;

    return (
        <div className="flex flex-col gap-2">
            {layers.map((layer, index) => {
                const saved = layerStyle(style, layer.name);
                const entries = legendOf(saved, layerColour(index));
                const title =
                    entries.length > 0 ? (
                        // Inline, as a paragraph may not stand in the label of a box.
                        <Text inline className="font-medium wrap-anywhere">
                            {t(':layer by :column', { layer: layer.name, column: saved!.by! })}
                        </Text>
                    ) : (
                        <Entry colour={saved?.colour ?? layerColour(index)} text={layer.name} />
                    );

                return (
                    <div key={layer.name} className="flex flex-col gap-1">
                        {several ? (
                            // A row high enough for a finger.
                            <Checkbox
                                label={<span className="flex min-h-6 items-center">{title}</span>}
                                checked={!hidden.includes(layer.name)}
                                onCheckedChange={(shown) => onToggle(layer.name, shown)}
                            />
                        ) : (
                            title
                        )}
                        {entries.length > 0 && !hidden.includes(layer.name) && (
                            // Under the name, not under the box.
                            <div className={several ? 'ps-7' : undefined}>
                                <Entries entries={entries} />
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}

function Entries({ entries }: { entries: { colour: string; text: string }[] }) {
    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {entries.map((entry, index) => (
                <li key={index} className="flex min-w-0">
                    <Entry {...entry} />
                </li>
            ))}
        </ul>
    );
}

function Entry({ colour, text }: { colour: string; text: string }) {
    return (
        <span className="flex min-w-0 items-center gap-2">
            <span
                className="size-3 shrink-0 rounded-full border border-zinc-300 dark:border-zinc-600"
                style={{ background: colour }}
            />
            <Text inline className="wrap-anywhere">
                {text}
            </Text>
        </span>
    );
}
