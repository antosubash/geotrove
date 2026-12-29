/** A saved style: its shape, the draft that the editor works on, and what MapLibre is told to draw. */

import type { ExpressionSpecification } from 'maplibre-gl';

import { layerColour } from '@/lib/layer-colour';
import type { MapVersion, Ramp } from '@/lib/dataset-map';

/** The most classes, stops and popup columns that the server takes. */
export const MOST = 64;

export interface ClassStyle {
    value: number;
    colour: string;
    label: string | null;
}

export interface Stop {
    value: string | number | boolean;
    colour: string;
    label: string | null;
}

export type Mode = 'single' | 'categories' | 'steps';

export interface LayerStyle {
    layer: string;
    colour: string | null;
    mode: Mode;
    by: string | null;
    stops: Stop[];
    label: string | null;
    popup: string[];
}

export type Style =
    /** `hidden` is a value that is not drawn. */
    | { type: 'ramp'; min: number; max: number; ramp: Ramp; hidden?: number | null }
    | { type: 'classes'; classes: ClassStyle[] }
    | { type: 'vector'; layers: LayerStyle[] }
    /** A NetCDF file: each variable that was styled has its own. */
    | { type: 'series'; variables: { variable: string; level: string | null; style: Style }[] };

export interface ClassDraft {
    value: string;
    colour: string;
    label: string;
}

export interface LayerDraft {
    layer: string;
    colour: string;
    mode: Mode;
    /** The column that colours, or an empty text for none. */
    by: string;
    stops: ClassDraft[];
    label: string;
    popup: string[];
}

/** What the fields of the editor hold. */
export interface Draft {
    kind: 'ramp' | 'classes' | 'vector';
    min: string;
    max: string;
    ramp: Ramp;
    hidden: string;
    classes: ClassDraft[];
    layers: LayerDraft[];
}

/** The style of the layer with this name, if one is saved. */
export function layerStyle(style: Style | null, name: string): LayerStyle | undefined {
    return style?.type === 'vector' ? style.layers.find((layer) => layer.layer === name) : undefined;
}

/** The fields filled with the saved style, or with what the map shows without one. */
export function draftFrom(map: MapVersion): Draft {
    const style = map.style;
    const range = style?.type === 'ramp' ? style : map.range;

    return {
        kind: map.kind === 'vector' ? 'vector' : style?.type === 'classes' || !map.range ? 'classes' : 'ramp',
        min: range ? String(below(range)) : '',
        max: range ? String(range.max) : '',
        ramp: style?.type === 'ramp' ? style.ramp : 'viridis',
        hidden: style?.type === 'ramp' && style.hidden != null ? String(style.hidden) : '',
        classes:
            style?.type === 'classes'
                ? style.classes.map((entry) => ({ ...entry, value: String(entry.value), label: entry.label ?? '' }))
                : [],
        layers: map.layers.map((layer, index) => {
            const saved = layerStyle(style, layer.name);

            return {
                layer: layer.name,
                colour: saved?.colour ?? layerColour(index),
                mode: saved?.mode ?? 'single',
                by: saved?.by ?? '',
                stops: (saved?.stops ?? []).map((stop) => ({
                    value: String(stop.value),
                    colour: stop.colour,
                    label: stop.label ?? '',
                })),
                label: saved?.label ?? '',
                popup: saved?.popup ?? [],
            };
        }),
    };
}

/**
 * The lowest value, or a little less where the range of a file is a single value, so that it can be saved. Less and
 * not more, because without a style that value is drawn in the colour of the highest.
 */
function below({ min, max }: { min: number; max: number }): number {
    // Far from zero, one less would be the same number again.
    return max > min ? min : max - Math.max(Math.abs(max) * 1e-6, 1);
}

/** What is sent to the server, which checks it and says what is wrong. */
export function payloadFrom(draft: Draft) {
    const label = (text: string) => text || null;

    if (draft.kind === 'ramp') {
        const hidden = draft.hidden.trim() === '' ? null : typed(draft.hidden);

        return { type: 'ramp', min: typed(draft.min), max: typed(draft.max), ramp: draft.ramp, hidden };
    }
    if (draft.kind === 'classes') {
        return {
            type: 'classes',
            classes: draft.classes.map((entry) => ({
                value: typed(entry.value),
                colour: entry.colour,
                label: label(entry.label),
            })),
        };
    }

    return {
        type: 'vector',
        layers: draft.layers.map((layer) => ({
            layer: layer.layer,
            colour: layer.colour,
            mode: layer.mode,
            by: layer.mode === 'single' ? null : label(layer.by),
            stops: layer.mode === 'single' ? [] : layer.stops.map((stop) => ({ ...stop, label: label(stop.label) })),
            label: label(layer.label),
            popup: layer.popup,
        })),
    };
}

/** A number as a number, and anything else as it was typed, for the server to refuse. */
function typed(text: string): number | string {
    const number = Number(text);

    return text.trim() !== '' && Number.isFinite(number) ? number : text;
}

/** The style as far as the fields can be drawn yet. Rows that are not filled in are left out. */
export function previewOf(draft: Draft, map: MapVersion): Style | null {
    const numeric = (text: string) => typeof typed(text) === 'number';

    if (draft.kind === 'ramp') {
        const usable = numeric(draft.min) && numeric(draft.max) && Number(draft.min) < Number(draft.max);

        const hidden = draft.hidden.trim() !== '' && numeric(draft.hidden) ? Number(draft.hidden) : null;

        return usable
            ? { type: 'ramp', min: Number(draft.min), max: Number(draft.max), ramp: draft.ramp, hidden }
            : null;
    }
    if (draft.kind === 'classes') {
        const classes = draft.classes
            .filter((entry) => numeric(entry.value))
            .slice(0, MOST)
            .map((entry) => ({ value: Number(entry.value), colour: entry.colour, label: entry.label || null }));

        return classes.length > 0 ? { type: 'classes', classes } : null;
    }

    return {
        type: 'vector',
        layers: draft.layers.map((layer) => {
            const kind = map.layers
                .find((other) => other.name === layer.layer)
                ?.fields.find((field) => field.name === layer.by)?.type;
            const mode = kind && (layer.mode !== 'steps' || kind === 'number') ? layer.mode : 'single';
            const seen = new Set<string | number | boolean>();
            const stops = (mode === 'single' ? [] : layer.stops).flatMap((stop) => {
                const value = valueOf(stop.value, kind!);
                if (value === null || seen.has(value)) {
                    return [];
                }
                seen.add(value);

                return [{ value, colour: stop.colour, label: stop.label || null }];
            });
            if (mode === 'steps') {
                stops.sort((a, b) => Number(a.value) - Number(b.value));
            }

            return {
                layer: layer.layer,
                colour: layer.colour,
                mode: stops.length > 0 ? mode : 'single',
                by: stops.length > 0 ? layer.by : null,
                stops,
                label: layer.label || null,
                popup: layer.popup,
            };
        }),
    };
}

function valueOf(text: string, kind: 'number' | 'string' | 'boolean'): string | number | boolean | null {
    if (kind === 'number') {
        const number = typed(text);

        return typeof number === 'number' ? number : null;
    }
    if (kind === 'boolean') {
        return text === 'true' ? true : text === 'false' ? false : null;
    }

    return text === '' ? null : text;
}

/** The colour of each shape of a layer. */
export function colourOf(style: LayerStyle | undefined, fallback: string): string | ExpressionSpecification {
    const other = style?.colour ?? fallback;
    if (!style?.by || style.mode === 'single' || style.stops.length === 0) {
        return other;
    }
    const value: ExpressionSpecification = ['get', style.by];
    if (style.mode === 'categories') {
        // `case` rather than `match`, which takes no booleans.
        const cases = style.stops.flatMap((stop) => [['==', value, stop.value], stop.colour]);

        return ['case', ...cases, other] as unknown as ExpressionSpecification;
    }
    const steps = style.stops.flatMap((stop) => [Number(stop.value), stop.colour]);

    // A shape without a number keeps the layer's colour.
    return [
        'case',
        ['==', ['typeof', value], 'number'],
        ['step', ['number', value, 0], other, ...steps],
        other,
    ] as unknown as ExpressionSpecification;
}

/** The entries of the legend of a layer that is coloured by a column. */
export function legendOf(style: LayerStyle | undefined, fallback: string): { colour: string; text: string }[] {
    if (!style?.by || style.mode === 'single' || style.stops.length === 0) {
        return [];
    }
    const other = style.colour ?? fallback;
    const entries = style.stops.map((stop) => ({
        colour: stop.colour,
        text: stop.label || (style.mode === 'steps' ? `${stop.value} and up` : String(stop.value)),
    }));

    return style.mode === 'steps'
        ? [{ colour: other, text: `Below ${style.stops[0]!.value}` }, ...entries]
        : [...entries, { colour: other, text: 'Other' }];
}

/** The values that a column has in these shapes of a map, each once and in order. */
export function columnValues(features: { properties: Record<string, unknown> }[], column: string): string[] {
    const values = features.flatMap((feature) => {
        const value = feature.properties[column];
        const usable = ['string', 'number', 'boolean'].includes(typeof value) && value !== '';

        return usable ? [String(value as string | number | boolean)] : [];
    });

    return [...new Set(values)].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
}
