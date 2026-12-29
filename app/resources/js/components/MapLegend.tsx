import { Checkbox, Text } from '@fluxui-dev/react';

import type { MapVersion } from '@/lib/dataset-map';
import { msg, t } from '@/lib/i18n';
import { layerColour } from '@/lib/layer-colour';
import { layerStyle, legendOf, type ClassStyle, type Style } from '@/lib/style';

type Geometry = MapVersion['layers'][number]['geometry'];

const GEOMETRIES: Record<Geometry, string> = {
    point: msg('Points'),
    line: msg('Lines'),
    polygon: msg('Polygons'),
    mixed: msg('Mixed shapes'),
};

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
                const geometry = t(GEOMETRIES[layer.geometry]);
                const title =
                    entries.length > 0 ? (
                        // Inline, as a paragraph may not stand in the label of a box.
                        <span className="flex min-w-0 flex-wrap items-baseline gap-x-2">
                            <Text inline className="font-medium wrap-anywhere">
                                {t(':layer by :column', { layer: layer.name, column: saved!.by! })}
                            </Text>
                            <span className="text-xs text-zinc-500 dark:text-zinc-400">{geometry}</span>
                        </span>
                    ) : (
                        <Entry
                            colour={saved?.colour ?? layerColour(index)}
                            text={layer.name}
                            geometry={layer.geometry}
                            detail={geometry}
                        />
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
                                <Entries entries={entries} geometry={layer.geometry} />
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}

function Entries({ entries, geometry }: { entries: { colour: string; text: string }[]; geometry?: Geometry }) {
    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {entries.map((entry, index) => (
                <li key={index} className="flex min-w-0">
                    <Entry {...entry} geometry={geometry} />
                </li>
            ))}
        </ul>
    );
}

function Entry({
    colour,
    text,
    geometry,
    detail,
}: {
    colour: string;
    text: string;
    geometry?: Geometry;
    detail?: string;
}) {
    return (
        <span className="flex min-w-0 items-center gap-2">
            <Swatch colour={colour} geometry={geometry} />
            <Text inline className="wrap-anywhere">
                {text}
            </Text>
            {detail && <span className="text-xs text-zinc-500 dark:text-zinc-400">{detail}</span>}
        </span>
    );
}

function Swatch({ colour, geometry }: { colour: string; geometry?: Geometry }) {
    if (geometry === 'polygon') {
        return (
            <span
                aria-hidden="true"
                className="size-3 shrink-0 rounded-[2px] border-2"
                style={{ borderColor: colour, background: `${colour}40` }}
            />
        );
    }

    if (geometry === 'line') {
        return <span aria-hidden="true" className="h-0.5 w-3.5 shrink-0 rounded-full" style={{ background: colour }} />;
    }

    return (
        <span
            aria-hidden="true"
            className="size-3 shrink-0 rounded-full border border-zinc-300 dark:border-zinc-600"
            style={{ background: colour }}
        />
    );
}
