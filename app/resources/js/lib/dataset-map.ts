/** A ready version drawn with MapLibre, over an outline of the countries that comes with the app. */

import {
    addProtocol,
    Map,
    type Popup,
    removeProtocol,
    type LayerSpecification,
    type RasterTileSource,
    type SourceSpecification,
    type StyleSpecification,
} from 'maplibre-gl';

import { latestOnly } from '@/lib/latest-only';
import { layerColour } from '@/lib/layer-colour';
import { addMapTools } from '@/lib/map-tools';
import { keepNorthUp, overOutline, plainMap } from '@/lib/outline-map';
import { openPopup, popupContent } from '@/lib/popup';
import { showValues } from '@/lib/raster-values';
import { colourOf, layerStyle, type Style } from '@/lib/style';

interface Change {
    version: MapVersion;
    look?: Look;
    onDrawn?: () => void;
}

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

/**
 * No tile is waited for longer than this. A change waits until every tile of the one before has ended, because a late
 * answer would otherwise be painted over the newer map.
 */
const SLOWEST = 60_000;

export interface Look {
    min: number;
    max: number;
    ramp: Ramp;
}

/** Why the tiles stopped: no access any more, the version was withdrawn, or two-step sign-in must be set up first. */
export type Ended = 'ended' | 'withdrawn' | 'two-step';

const ENDED: Record<number, Ended> = { 403: 'two-step', 404: 'ended', 410: 'withdrawn' };

/** A transparent picture of one pixel, for a place where a raster has no tile. */
const NOTHING = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=';

let maps = 0;
const schemes = new WeakMap<Map, string>();
/** What each map shows now, for its popups. */
const styles = new WeakMap<Map, Style | null>();
/** The layers that the visitor has switched off, which a new style leaves off. */
const hidden = new WeakMap<Map, ReadonlySet<string>>();
/** The address of the tiles that each map asks for now. */
const shown = new WeakMap<Map, string>();
/** The changes of each raster that wait their turn. */
const queues = new WeakMap<Map, (change: Change) => void>();
/** Which map of a NetCDF file each map shows now. */
const places = new WeakMap<Map, MapAt>();
/** Closes the popup with the values of a raster. */
const closers = new WeakMap<Map, () => void>();
/** The popup that each map has open. */
const popups = new WeakMap<Map, Popup>();

/**
 * Draws a version in `element`. Tiles are asked for one by one, and each request checks access. When one is
 * refused, the map is removed and `onEnded` is called with the reason. The caller removes the map otherwise.
 */
export async function createDatasetMap(
    element: HTMLElement,
    version: MapVersion,
    { onEnded }: { onEnded: (reason: Ended) => void },
): Promise<Map> {
    // A protocol of its own lets this map see the status of its tiles, which MapLibre does not pass on.
    const scheme = `tiles${++maps}`;
    let ended = false;
    let map: Map | undefined;

    addProtocol(scheme, async ({ url }, abort) => {
        const response = await fetch(url.slice(`${scheme}://`.length), {
            // Without this, someone who must set up two-step sign-in is led to that page instead of being told.
            headers: { accept: 'application/json' },
            // The changes of a raster wait for one another, so none waits for ever for a tile.
            signal:
                version.kind === 'raster'
                    ? AbortSignal.any([abort.signal, AbortSignal.timeout(SLOWEST)])
                    : abort.signal,
        });
        if (response.status === 204) {
            return { data: version.kind === 'raster' ? bytesOf(NOTHING) : new ArrayBuffer(0) };
        }
        const reason = ENDED[response.status];
        if (reason && !ended) {
            ended = true;
            map?.remove();
            onEnded(reason);
        }
        if (!response.ok) {
            throw new Error(`The tile could not be loaded: ${response.status}`);
        }

        return { data: await response.arrayBuffer() };
    });

    const [west, south, east, north] = version.bounds;
    const bounds: [[number, number], [number, number]] = [
        [west, south],
        [east, north],
    ];
    // A single point has no size, and would otherwise be shown as close as the map goes.
    const fitBoundsOptions = { padding: 24, maxZoom: Math.max(version.maxzoom, 4) };
    map = new Map({
        container: element,
        style: datasetStyle(version, scheme),
        bounds,
        fitBoundsOptions,
        ...plainMap(),
    });
    keepNorthUp(map);
    addMapTools(map, bounds, fitBoundsOptions);
    schemes.set(map, scheme);
    shown.set(map, tileUrl(scheme, version));
    styles.set(map, version.style);
    if (version.at) places.set(map, version.at);
    if (version.kind === 'vector') {
        showPopups(map, version);
    } else {
        const made = map;
        closers.set(
            map,
            showValues(
                map,
                version.version_id,
                () => styles.get(made) ?? null,
                () => places.get(made),
            ),
        );
    }
    map.once('remove', () => removeProtocol(scheme));

    return map;
}

/** Draws the map again as this style says. The map keeps its place. */
export function applyStyle(map: Map, version: MapVersion, style: Style | null): void {
    const scheme = schemes.get(map);
    if (scheme) {
        styles.set(map, style);
        shown.set(map, tileUrl(scheme, { ...version, style }));
        map.setStyle(datasetStyle({ ...version, style }, scheme, hidden.get(map)));
    }
}

/** Takes these layers of a vector file off the map, and shows all others. */
export function hideLayers(map: Map, version: MapVersion, names: string[]): void {
    // Nothing to draw again, as when the map has just been made.
    if (names.length === 0 && !hidden.get(map)?.size) return;
    hidden.set(map, new Set(names));
    // It may tell of a shape that is not there any more.
    popups.get(map)?.remove();
    applyStyle(map, version, styles.get(map) ?? null);
}

/** A tap on a shape shows the columns that its layer's style names. */
function showPopups(map: Map, version: MapVersion): void {
    map.on('click', ({ point, lngLat }) => {
        popups.get(map)?.remove();
        const style = styles.get(map) ?? null;
        const shown = version.layers.flatMap((layer, index) => {
            const columns = layerStyle(style, layer.name)?.popup ?? [];

            return columns.length > 0 ? [{ index, columns }] : [];
        });
        const ids = shown.flatMap(({ index }) => ['area', 'line', 'point'].map((part) => `data-${index}-${part}`));
        // A finger is wider than a point or a line.
        const near: [[number, number], [number, number]] = [
            [point.x - 6, point.y - 6],
            [point.x + 6, point.y + 6],
        ];
        const feature = ids.length > 0 ? map.queryRenderedFeatures(near, { layers: ids })[0] : undefined;
        if (!feature) {
            return;
        }
        const { columns } = shown.find(({ index }) => feature.layer.id.startsWith(`data-${index}-`))!;
        popups.set(map, openPopup(map, lngLat, popupContent(columns, feature.properties)));
    });
}

/**
 * Shows a raster as this version and these colours say. Changes are drawn one at a time, and of those asked for
 * meanwhile only the last, so that no late tile of an earlier one covers it. `onDrawn` hears of the change after
 * which nothing waits.
 */
export function drawLatest(map: Map, version: MapVersion, look?: Look, onDrawn?: () => void): void {
    let queue = queues.get(map);
    if (!queue) {
        queue = latestOnly<Change>(
            (change) => draw(map, change.version, change.look),
            (change) => change.onDrawn?.(),
        );
        queues.set(map, queue);
    }
    queue({ version, look, onDrawn });
}

/** The old picture stays until the new one is there, which is when the answer resolves. */
function draw(map: Map, version: MapVersion, look?: Look): Promise<void> {
    const scheme = schemes.get(map);
    const source = map.getSource<RasterTileSource>('data');
    if (!source) {
        return new Promise((resolve) => map.once('style.load', () => void draw(map, version, look).then(resolve)));
    }
    const before = places.get(map);
    if (before?.variable !== version.at?.variable || before?.step !== version.at?.step) {
        // It tells of the map before.
        closers.get(map)?.();
    }
    if (version.at) places.set(map, version.at);
    styles.set(map, version.style);
    if (!scheme) return Promise.resolve();

    const url = tileUrl(scheme, version, look);
    // Asked for again, every tile would be fetched and checked a second time.
    if (url === shown.get(map)) {
        return map.areTilesLoaded() ? Promise.resolve() : idle(map);
    }
    const change = () => {
        shown.set(map, url);
        map.getSource<RasterTileSource>('data')?.setTiles([url]);

        return idle(map);
    };

    // Tiles on their way, such as the first ones, would otherwise arrive later and cover the new ones.
    return map.areTilesLoaded() ? change() : idle(map).then(change);
}

/** Resolves once every tile asked for has ended and is drawn, or the map is gone. */
function idle(map: Map): Promise<void> {
    return new Promise((resolve) => {
        const done = () => {
            map.off('idle', done);
            map.off('remove', done);
            resolve();
        };
        map.on('idle', done);
        map.on('remove', done);
    });
}

function tileUrl(scheme: string, version: MapVersion, look?: Look): string {
    const url = `${scheme}:///versions/${version.version_id}/${version.kind}/{z}/{x}/{y}`;
    const { style, at } = version;
    const query = at ? [`variable=${at.variable}&step=${at.step}`] : [];
    if (!look && style?.type === 'classes') {
        const classes = style.classes.map((entry) => `${entry.value}:${entry.colour.slice(1)}`);
        // A number such as `1e+21` has a sign that would be read as a space.
        query.push(`classes=${encodeURIComponent(classes.join(','))}`);
    } else {
        const drawn = look ?? (style?.type === 'ramp' ? style : undefined);
        if (drawn) query.push(`min=${drawn.min}&max=${drawn.max}&ramp=${drawn.ramp}`);
    }

    return query.length > 0 ? `${url}?${query.join('&')}` : url;
}

export function datasetStyle(version: MapVersion, scheme: string, off?: ReadonlySet<string>): StyleSpecification {
    const tiles = { tiles: [tileUrl(scheme, version)], bounds: version.bounds, maxzoom: version.maxzoom };
    const data: SourceSpecification =
        version.kind === 'raster'
            ? // No `minzoom`: the server also draws tiles further out than the smallest overview.
              { type: 'raster', tileSize: 256, ...tiles }
            : { type: 'vector', minzoom: version.minzoom, ...tiles };

    return overOutline(
        data,
        version.kind === 'raster'
            ? // Pixels stay sharp, as they are in the file.
              [{ id: 'data', type: 'raster', source: 'data', paint: { 'raster-resampling': 'nearest' } }]
            : vectorLayers(version).map((layer) =>
                  'source-layer' in layer && off?.has(layer['source-layer']!)
                      ? ({ ...layer, layout: { ...layer.layout, visibility: 'none' } } as LayerSpecification)
                      : layer,
              ),
    );
}

/** All areas first, then all lines, then all points, so that nothing small is covered, and all labels on top. */
function vectorLayers(version: MapVersion): LayerSpecification[] {
    const each = (draw: (name: string, colour: ReturnType<typeof colourOf>, id: string) => LayerSpecification[]) =>
        version.layers.flatMap((layer, index) =>
            draw(layer.name, colourOf(layerStyle(version.style, layer.name), layerColour(index)), `data-${index}`),
        );

    return [
        ...each((name, colour, id) => [
            {
                id: `${id}-area`,
                type: 'fill',
                source: 'data',
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'fill-color': colour, 'fill-opacity': typeof colour === 'string' ? 0.25 : 0.6 },
            },
            {
                id: `${id}-edge`,
                type: 'line',
                source: 'data',
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'line-color': colour, 'line-width': 1 },
            },
        ]),
        ...each((name, colour, id) => [
            {
                id: `${id}-line`,
                type: 'line',
                source: 'data',
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'LineString'],
                paint: { 'line-color': colour, 'line-width': 2 },
            },
        ]),
        ...each((name, colour, id) => [
            {
                id: `${id}-point`,
                type: 'circle',
                source: 'data',
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Point'],
                paint: {
                    'circle-color': colour,
                    'circle-radius': 4,
                    'circle-stroke-color': '#ffffff',
                    'circle-stroke-width': 1,
                },
            },
        ]),
        ...version.layers.flatMap((layer, index): LayerSpecification[] => {
            const column = layerStyle(version.style, layer.name)?.label;

            return column
                ? [
                      {
                          id: `data-${index}-label`,
                          type: 'symbol',
                          source: 'data',
                          'source-layer': layer.name,
                          // Without an address for fonts, MapLibre draws the letters with the browser's own.
                          layout: {
                              'text-field': ['to-string', ['get', column]],
                              'text-size': 12,
                              'text-variable-anchor': ['top', 'bottom', 'left', 'right'],
                              'text-radial-offset': 0.6,
                          },
                          paint: { 'text-color': '#27272a', 'text-halo-color': '#ffffff', 'text-halo-width': 1.5 },
                      },
                  ]
                : [];
        }),
    ];
}

function bytesOf(base64: string): ArrayBuffer {
    return Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0)).buffer;
}
