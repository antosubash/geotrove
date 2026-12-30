/** Ready versions drawn with MapLibre, over an outline of the countries that comes with the app. */

import { Map, type LngLat, type PaddingOptions, type StyleSpecification } from 'maplibre-gl';

import { framing } from '@/lib/frame';
import { type BasemapId, DEFAULT_BASEMAP } from '@/lib/basemaps';
import { msg } from '@/lib/i18n';
import { createLayer, drawLayer, dropLayer, partsOf, sourceOf, tileUrl, type Layer } from '@/lib/map-layer';
import { addMapTools } from '@/lib/map-tools';
import { keepNorthUp, overOutline, plainMap } from '@/lib/outline-map';
import { popupContent } from '@/lib/popup';
import { showTaps, type Target } from '@/lib/raster-values';
import { layerStyle, type Style } from '@/lib/style';

export type Ramp = 'viridis' | 'magma' | 'grey';

/** What the server says about a version that can be drawn. */
export interface MapVersion {
    version_id: string;
    kind: 'raster' | 'vector';
    /** West, south, east and north in degrees. */
    bounds: [number, number, number, number];
    minzoom: number;
    maxzoom: number;
    /** The values that the colours run between, if a change of them changes the picture. */
    range: { min: number; max: number } | null;
    ramp: boolean;
    /** Whether the values of a raster can be given colours one by one. */
    classes: boolean;
    /** How the owner saved the map, if they did. */
    style: Style | null;
    /** `too_small` counts shapes too small for the last zoom level, or is `null` if they could not be counted. */
    layers: {
        name: string;
        geometry: 'point' | 'line' | 'polygon' | 'mixed';
        too_small: number | null;
        /** Rows of a table that are not on the map, which only the owner is told. */
        skipped?: number | null;
        fields: { name: string; type: 'number' | 'string' | 'boolean' }[];
    }[];
    /** From this zoom level on no shape of a vector file is left out, or `null` if some are even at the last. */
    complete_from: number | null;
    /** The variables of a NetCDF file. Missing or `null` for a file with one map. */
    series?: Variable[] | null;
    /** Which of those maps is meant. Set by the page. */
    at?: MapAt;
}

export interface Variable {
    name: string;
    level: string | null;
    title: string;
    unit: string | null;
    range: { min: number; max: number } | null;
    /** `null` for a variable without time. */
    times: (string | null)[];
}

/** The place of a variable and of its time step, both from 0. */
export interface MapAt {
    variable: number;
    step: number;
}

export interface Look {
    min: number;
    max: number;
    ramp: Ramp;
}

/** Draws of a layer of a vector file only the shapes whose column holds the value. */
export interface Only {
    sourceLayer: string;
    column: string;
    value: string;
}

/** One dataset on a map with several. */
export interface MapLayer {
    /** A name of its own among the layers of the map. */
    id: string;
    /** With the style and, for a NetCDF file, the place to show, as `mapAt` gives them. */
    version: MapVersion;
    title: string;
    /** From 0 to 1. */
    opacity?: number;
    shown?: boolean;
    /** The layers of a vector file that are switched off. */
    off?: string[];
    /** The layers of a vector file of which only the shapes with this value are drawn. */
    only?: Only[];
}

/** Why the tiles stopped: no access any more, the version was withdrawn, or two-step sign-in must be set up first. */
export type Ended = 'ended' | 'withdrawn' | 'two-step';

const ENDED: Record<number, Ended> = { 403: 'two-step', 404: 'ended', 410: 'withdrawn' };

type Bounds = [[number, number], [number, number]];

/** What a map holds beside what MapLibre knows. */
interface State {
    /** From bottom to top. */
    layers: Layer[];
    /** Versions whose tiles were refused. They are not drawn again. */
    refused: Set<string>;
    over: boolean;
    add: (id: string, version: MapVersion, title: string) => Layer;
    /** Closes the popup of a tap. */
    close: () => void;
    /** Where the button for the whole map goes, kept up to date for it. */
    bounds: Bounds;
    fit: { padding: number | PaddingOptions; maxZoom: number };
    /** What lies over the edges of a map that fills the window. */
    clear?: PaddingOptions;
    view?: MapVersion['bounds'];
    basemap: BasemapId;
}

const states = new WeakMap<Map, State>();

/**
 * Draws a version in `element`. Tiles are asked for one by one, and each request checks access. When one is
 * refused, the map is removed and `onEnded` is called with the reason. The caller removes the map otherwise.
 */
export async function createDatasetMap(
    element: HTMLElement,
    version: MapVersion,
    {
        onEnded,
        clear,
    }: {
        onEnded: (reason: Ended) => void;
        /** For a map that fills the window: how far in from each edge its data starts. */
        clear?: PaddingOptions;
    },
): Promise<Map> {
    const map: Map = createMap(element, {
        view: undefined,
        clear,
        layers: [{ id: 'data', version, title: '' }],
        label: undefined,
        onEnded,
        // The only layer is all there is to see.
        onRefused: (_id, reason) => {
            map.remove();
            onEnded(reason);
        },
        source: () => 'data',
    });

    return map;
}

/**
 * Draws several datasets on one map, the first at the bottom. When the tiles of one are refused, only that one goes
 * and `onLayerEnded` is told. Two-step sign-in ends the whole map, as `onEnded` says. `view` is what the map opens
 * with, and otherwise all layers that are shown. The caller removes the map otherwise.
 */
export async function createLayeredMap(
    element: HTMLElement,
    layers: MapLayer[],
    {
        view,
        clear,
        onEnded,
        onLayerEnded,
    }: {
        view?: MapVersion['bounds'];
        /** As for `createDatasetMap`. */
        clear?: PaddingOptions;
        onEnded: (reason: Ended) => void;
        onLayerEnded: (id: string, reason: Ended) => void;
    },
): Promise<Map> {
    let sources = 0;

    return createMap(element, {
        view,
        clear,
        layers,
        label: msg('Show the whole map'),
        onEnded,
        onRefused: onLayerEnded,
        source: () => `layer-${++sources}`,
    });
}

function createMap(
    element: HTMLElement,
    {
        view,
        clear,
        layers,
        label,
        onEnded,
        onRefused,
        source,
    }: {
        view: MapVersion['bounds'] | undefined;
        clear?: PaddingOptions;
        layers: MapLayer[];
        /** Set for a map with several layers. */
        label: string | undefined;
        onEnded: (reason: Ended) => void;
        onRefused: (id: string, reason: Ended) => void;
        source: () => string;
    },
): Map {
    let map: Map | undefined;
    const state: State = {
        layers: [],
        refused: new Set(),
        over: false,
        add: (id, version, title) => {
            const layer: Layer = createLayer(
                source(),
                id,
                version,
                title,
                (status) => refused(layer, status),
                label !== undefined || undefined,
            );

            return layer;
        },
        close: () => {},
        bounds: [
            [0, 0],
            [0, 0],
        ],
        fit: { padding: 24, maxZoom: 4 },
        clear,
        view,
        basemap: DEFAULT_BASEMAP,
    };

    function refused(layer: Layer, status: number): void {
        const reason = ENDED[status];
        if (!reason || state.over || layer.gone) return;
        if (reason === 'two-step') {
            state.over = true;
            map?.remove();
            onEnded(reason);

            return;
        }
        // The same version may be on the map twice.
        state.refused.add(layer.version.version_id);
        const lost = state.layers.filter((other) => other.version.version_id === layer.version.version_id);
        state.layers = state.layers.filter((other) => !lost.includes(other));
        lost.forEach(dropLayer);
        frame(state);
        // It may tell of a dataset that has just gone.
        state.close();
        if (label) redraw(map!);
        lost.forEach((other) => onRefused(other.id, reason));
    }

    state.layers = layers.map((layer) => {
        const made = state.add(layer.id, layer.version, layer.title);
        applyLayer(made, layer);

        return made;
    });

    frame(state);

    map = new Map({
        container: element,
        style: composed(state),
        bounds: state.bounds,
        fitBoundsOptions: state.fit,
        // Each source keeps tiles for zoom levels left behind, which ten of them on a phone cannot all do.
        ...(label ? { maxTileCacheZoomLevels: 1 } : {}),
        ...plainMap(),
        // Nobody has to scroll past one that fills the window.
        cooperativeGestures: !clear,
        // A printed page would else have an empty box where the map is.
        canvasContextAttributes: { preserveDrawingBuffer: true },
    });
    keepNorthUp(map);
    addMapTools(map, state.bounds, state.fit, label);
    states.set(map, state);
    const made = map;
    // Listens to every map: which layers it has may change.
    state.close = showTaps(made, (place) => targets(made, state, place, label !== undefined));
    map.once('remove', () => state.layers.forEach(dropLayer));

    return map;
}

/** The view asked for, or else all that is shown now. Changed in place, as the button holds both. */
function frame({ layers, view, bounds, fit, clear }: State): void {
    const shown = layers.filter((layer) => layer.shown);
    const { box, padding, maxZoom } = framing(
        view,
        shown.map((layer) => layer.version),
    );
    bounds[0] = [box[0], box[1]];
    bounds[1] = [box[2], box[3]];
    fit.padding = view || !clear ? padding : clear;
    fit.maxZoom = maxZoom;
}

function applyLayer(layer: Layer, { title, opacity = 1, shown = true, off = [], only }: MapLayer): void {
    layer.title = title;
    layer.opacity = opacity;
    layer.shown = shown;
    layer.off = new Set(off);
    layer.only = only;
}

/**
 * Makes a map of `createLayeredMap` show these layers, the first at the bottom. Only what changed is asked for
 * again. A layer whose tiles were refused stays off.
 */
export function setLayers(map: Map, layers: MapLayer[]): void {
    const state = states.get(map);
    if (!state || state.over) return;
    const left = new globalThis.Map(state.layers.map((layer) => [layer.id, layer]));
    const redrawn: [Layer, MapVersion][] = [];
    let close = false;
    const next = layers.flatMap((asked) => {
        const { version } = asked;
        if (state.refused.has(version.version_id)) return [];
        let layer = left.get(asked.id);
        left.delete(asked.id);
        // Another version has other bounds and zoom levels, so it starts afresh.
        if (layer && layer.version.version_id !== version.version_id) {
            dropLayer(layer);
            layer = undefined;
            close = true;
        }
        if (!layer) {
            layer = state.add(asked.id, version, asked.title);
            applyLayer(layer, asked);

            return [layer];
        }
        const wasShown = layer.shown;
        const before = JSON.stringify([layer.shown, [...layer.off], layer.only, layer.version.at]);
        applyLayer(layer, asked);
        close ||= before !== JSON.stringify([layer.shown, [...layer.off], asked.only, version.at]);
        if (version.kind === 'raster' && wasShown && layer.shown) {
            // A raster on the map changes one step at a time.
            redrawn.push([layer, version]);
        } else {
            layer.turn += 1;
            layer.version = version;
            layer.url = tileUrl(layer.scheme, version);
        }

        return [layer];
    });
    left.forEach(dropLayer);
    close ||= left.size > 0;
    state.layers = next;
    frame(state);
    if (close) state.close();
    redraw(map);
    redrawn.forEach(([layer, version]) => drawLayer(map, layer, { version }, () => state.close()));
}

/** The shapes of one layer of a dataset on a map with several, as far as the map has loaded them. */
export function shapesOf(map: Map, id: string, sourceLayer: string) {
    const layer = states.get(map)?.layers.find((one) => one.id === id);

    return layer && map.getSource(layer.source) ? map.querySourceFeatures(layer.source, { sourceLayer }) : [];
}

/** Gives the map its whole style again. MapLibre changes only what differs, and keeps the tiles of the rest. */
function redraw(map: Map): void {
    const state = states.get(map)!;
    const style = composed(state);
    // A map with one dataset never changes its order.
    if (state.layers.length > 1) {
        reorder(
            map,
            style.layers.map((part) => part.id),
        );
    }
    map.setStyle(style);
}

/**
 * Puts the parts that the map has into this order. Left to `setStyle`, a part that moves is taken off and added
 * again, and MapLibre then asks for all tiles of its source once more.
 */
function reorder(map: Map, wanted: string[]): void {
    // Empty until the style is there, when nothing has been asked for yet.
    const have = map.getLayersOrder();
    const kept = wanted.filter((id) => have.includes(id));
    const now = have.filter((id) => kept.includes(id));
    if (kept.every((id, index) => now[index] === id)) return;
    // From the top down, each below the one that was placed before it.
    for (let index = kept.length - 1; index >= 0; index--) {
        map.moveLayer(kept[index]!, kept[index + 1]);
    }
}

function composed({ layers, basemap }: Pick<State, 'layers' | 'basemap'>): StyleSpecification {
    const shown = layers.filter((layer) => layer.shown);

    return overOutline(
        Object.fromEntries(shown.map((layer) => [layer.source, sourceOf(layer)])),
        shown.flatMap(partsOf),
        basemap,
    );
}

/** What a tap at this place finds, from the top down. */
function targets(map: Map, state: State, place: LngLat, several: boolean): Target[] {
    return state.layers
        .filter((layer) => layer.shown)
        .reverse()
        .flatMap((layer): Target[] => {
            const { version } = layer;
            const title = several ? layer.title : undefined;
            if (version.kind === 'raster') {
                return [
                    {
                        title,
                        versionId: version.version_id,
                        style: version.style,
                        at: version.at,
                        // Outside them there is nothing to ask for, unless this is the only layer and says so.
                        bounds: several ? version.bounds : undefined,
                    },
                ];
            }
            const content = found(map, layer, place);

            return content ? [{ title, content }] : [];
        });
}

/** The columns that the style names, of the shape of a vector file at this place. */
function found(map: Map, { version, source }: Layer, place: LngLat): HTMLElement | undefined {
    const popups = version.layers.flatMap((layer, index) => {
        const columns = layerStyle(version.style, layer.name)?.popup ?? [];

        return columns.length > 0 ? [{ prefix: `${source}-${index}-`, columns }] : [];
    });
    if (popups.length === 0) return;
    const ids = popups.flatMap(({ prefix }) => ['area', 'line', 'point'].map((part) => `${prefix}${part}`));
    const point = map.project(place);
    // A finger is wider than a point or a line.
    const near: [[number, number], [number, number]] = [
        [point.x - 6, point.y - 6],
        [point.x + 6, point.y + 6],
    ];
    const feature = map.queryRenderedFeatures(near, { layers: ids })[0];
    if (!feature) return;
    const { columns } = popups.find(({ prefix }) => feature.layer.id.startsWith(prefix))!;

    return popupContent(columns, feature.properties);
}

/** The only layer of a map of `createDatasetMap`. */
function only(map: Map): Layer | undefined {
    return states.get(map)?.layers[0];
}

/** Draws the map again as this style says. The map keeps its place. */
export function applyStyle(map: Map, version: MapVersion, style: Style | null): void {
    const layer = only(map);
    if (layer) {
        layer.version = { ...version, at: version.at ?? layer.version.at, style };
        layer.url = tileUrl(layer.scheme, layer.version);
        redraw(map);
    }
}

/** Takes these layers of a vector file off the map, and shows all others. */
export function hideLayers(map: Map, version: MapVersion, names: string[]): void {
    const layer = only(map);
    // Nothing to draw again, as when the map has just been made.
    if (!layer || (names.length === 0 && layer.off.size === 0)) return;
    layer.off = new Set(names);
    // It may tell of a shape that is not there any more.
    states.get(map)!.close();
    applyStyle(map, version, layer.version.style);
}

/**
 * Shows a raster as this version and these colours say. Changes are drawn one at a time, and of those asked for
 * meanwhile only the last. `onDrawn` hears of the change after which nothing waits.
 */
export function drawLatest(map: Map, version: MapVersion, look?: Look, onDrawn?: () => void): void {
    const layer = only(map);
    if (layer) drawLayer(map, layer, { version, look, onDrawn }, () => states.get(map)!.close());
}

/** Switches the background map. The map keeps its place and its dataset tiles. */
export function setBasemap(map: Map, basemap: BasemapId): void {
    const state = states.get(map);
    if (!state || state.over || state.basemap === basemap) return;
    state.basemap = basemap;
    redraw(map);
}

/** Changes how opaque the dataset layer is drawn, from 0 to 1. */
export function setOpacity(map: Map, opacity: number): void {
    const layer = only(map);
    const clamped = Math.max(0, Math.min(1, opacity));
    if (!layer || layer.opacity === clamped) return;
    layer.opacity = clamped;
    redraw(map);
}

/** The style of a map with this version alone. */
export function datasetStyle(
    version: MapVersion,
    scheme: string,
    off?: ReadonlySet<string>,
    basemap: BasemapId = DEFAULT_BASEMAP,
): StyleSpecification {
    const url = tileUrl(scheme, version);
    const layer = { source: 'data', version, url, opacity: 1, shown: true, off: off ?? new Set<string>() };

    return composed({ layers: [layer as Layer], basemap });
}
