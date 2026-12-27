/** A ready version drawn with MapLibre, over an outline of the countries that comes with the app. */

import {
    addProtocol,
    Map,
    type GeoJSONSourceSpecification,
    NavigationControl,
    removeProtocol,
    setWorkerUrl,
    type LayerSpecification,
    type RasterTileSource,
    type SourceSpecification,
    type StyleSpecification,
} from 'maplibre-gl';
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url';
import 'maplibre-gl/dist/maplibre-gl.css';

import outline from '@/assets/world.json';
import { layerColour } from '@/lib/layer-colour';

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
    /** `too_small` counts shapes too small for the last zoom level, or is `null` if they could not be counted. */
    layers: { name: string; geometry: 'point' | 'line' | 'polygon' | 'mixed'; too_small: number | null }[];
    /** From this zoom level on no shape of a vector file is left out, or `null` if some are even at the last. */
    complete_from: number | null;
}

export interface Look {
    min: number;
    max: number;
    ramp: Ramp;
}

/** A transparent picture of one pixel, for a place where a raster has no tile. */
const NOTHING = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=';

setWorkerUrl(workerUrl);

let maps = 0;
const schemes = new WeakMap<Map, string>();

/**
 * Draws a version in `element`. Tiles are asked for one by one, and each request checks access. When one is not
 * found, the map is removed and `onEnded` is called. The caller removes the map otherwise.
 */
export async function createDatasetMap(
    element: HTMLElement,
    version: MapVersion,
    { onEnded }: { onEnded: () => void },
): Promise<Map> {
    // A protocol of its own lets this map see the status of its tiles, which MapLibre does not pass on.
    const scheme = `tiles${++maps}`;
    let ended = false;
    let map: Map | undefined;

    addProtocol(scheme, async ({ url }, abort) => {
        const response = await fetch(url.slice(`${scheme}://`.length), { signal: abort.signal });
        if (response.status === 204) {
            return { data: version.kind === 'raster' ? bytesOf(NOTHING) : new ArrayBuffer(0) };
        }
        if (response.status === 404 && !ended) {
            ended = true;
            map?.remove();
            onEnded();
        }
        if (!response.ok) {
            throw new Error(`The tile could not be loaded: ${response.status}`);
        }

        return { data: await response.arrayBuffer() };
    });

    const [west, south, east, north] = version.bounds;
    map = new Map({
        container: element,
        style: datasetStyle(version, scheme),
        bounds: [
            [west, south],
            [east, north],
        ],
        // A single point has no size, and would otherwise be shown as close as the map goes.
        fitBoundsOptions: { padding: 24, maxZoom: Math.max(version.maxzoom, 4) },
        // One finger scrolls the page past the map; two move the map.
        cooperativeGestures: true,
        attributionControl: false,
        // North stays up: there is no control to turn back.
        dragRotate: false,
        touchPitch: false,
    });
    map.touchZoomRotate.disableRotation();
    map.keyboard.disableRotation();
    schemes.set(map, scheme);
    map.once('remove', () => removeProtocol(scheme));
    map.addControl(new NavigationControl({ showCompass: false }), 'top-right');

    return map;
}

/** Draws a raster again in other colours. */
export function setLook(map: Map, version: MapVersion, look: Look): void {
    const scheme = schemes.get(map);
    const source = map.getSource<RasterTileSource>('data');
    if (!source) {
        // MapLibre adds the sources a frame after the map is made.
        map.once('style.load', () => setLook(map, version, look));
    } else if (scheme) {
        source.setTiles([tileUrl(scheme, version, look)]);
    }
}

function tileUrl(scheme: string, version: MapVersion, look?: Look): string {
    const url = `${scheme}:///versions/${version.version_id}/${version.kind}/{z}/{x}/{y}`;

    return look ? `${url}?min=${look.min}&max=${look.max}&ramp=${look.ramp}` : url;
}

/** The outline of the countries, under whatever a map shows. */
export const countries: { sources: StyleSpecification['sources']; layers: LayerSpecification[] } = {
    sources: { outline: { type: 'geojson', data: outline as GeoJSONSourceSpecification['data'] } },
    layers: [
        { id: 'sea', type: 'background', paint: { 'background-color': '#dbe4ea' } },
        { id: 'land', type: 'fill', source: 'outline', paint: { 'fill-color': '#f4f4f1' } },
        { id: 'borders', type: 'line', source: 'outline', paint: { 'line-color': '#a1a1aa', 'line-width': 0.8 } },
    ],
};

export function datasetStyle(version: MapVersion, scheme: string): StyleSpecification {
    const tiles = { tiles: [tileUrl(scheme, version)], bounds: version.bounds, maxzoom: version.maxzoom };
    const data: SourceSpecification =
        version.kind === 'raster'
            ? // No `minzoom`: the server also draws tiles further out than the smallest overview.
              { type: 'raster', tileSize: 256, ...tiles }
            : { type: 'vector', minzoom: version.minzoom, ...tiles };

    return {
        version: 8,
        sources: { ...countries.sources, data },
        layers: [
            ...countries.layers,
            ...(version.kind === 'raster'
                ? // Pixels stay sharp, as they are in the file.
                  [{ id: 'data', type: 'raster', source: 'data', paint: { 'raster-resampling': 'nearest' } } as const]
                : vectorLayers(version)),
        ],
    };
}

/** All areas first, then all lines, then all points, so that nothing small is covered. */
function vectorLayers(version: MapVersion): LayerSpecification[] {
    const each = (draw: (name: string, colour: string, id: string) => LayerSpecification[]) =>
        version.layers.flatMap((layer, index) => draw(layer.name, layerColour(index), `data-${index}`));

    return [
        ...each((name, colour, id) => [
            {
                id: `${id}-area`,
                type: 'fill',
                source: 'data',
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'fill-color': colour, 'fill-opacity': 0.25 },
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
    ];
}

function bytesOf(base64: string): ArrayBuffer {
    return Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0)).buffer;
}
