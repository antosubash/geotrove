/** A ready version drawn with MapLibre, over an outline of the countries that comes with the app. */

import {
    addProtocol,
    Map,
    type GeoJSONSourceSpecification,
    NavigationControl,
    Popup,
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
import { colourOf, layerStyle, type Style } from '@/lib/style';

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
/** What each map shows now, for its popups. */
const styles = new WeakMap<Map, Style | null>();

/**
 * Draws a version in `element`. Tiles are asked for one by one, and each request checks access. When one is
 * refused, the map is removed and `onEnded` is called, with whether the version was withdrawn. The caller removes the map otherwise.
 */
export async function createDatasetMap(
    element: HTMLElement,
    version: MapVersion,
    { onEnded }: { onEnded: (isWithdrawn: boolean) => void },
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
        if ((response.status === 404 || response.status === 410) && !ended) {
            ended = true;
            map?.remove();
            onEnded(response.status === 410);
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
    styles.set(map, version.style);
    if (version.kind === 'vector') {
        showPopups(map, version);
    }
    map.once('remove', () => removeProtocol(scheme));
    map.addControl(new NavigationControl({ showCompass: false }), 'top-right');

    return map;
}

/** Draws the map again as this style says. The map keeps its place. */
export function applyStyle(map: Map, version: MapVersion, style: Style | null): void {
    const scheme = schemes.get(map);
    if (scheme) {
        styles.set(map, style);
        map.setStyle(datasetStyle({ ...version, style }, scheme));
    }
}

/** A tap on a shape shows the columns that its layer's style names. */
function showPopups(map: Map, version: MapVersion): void {
    let popup: Popup | undefined;
    map.on('click', ({ point, lngLat }) => {
        popup?.remove();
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
        popup = new Popup({ maxWidth: 'min(280px, 80vw)' })
            .setLngLat(lngLat)
            .setDOMContent(popupContent(columns, feature.properties))
            .addTo(map);
    });
}

/** Names and values come from uploaded files, so they are only ever text. */
export function popupContent(columns: string[], properties: Record<string, unknown>): HTMLElement {
    const list = document.createElement('dl');
    list.className = 'max-h-48 overflow-y-auto pr-4 text-sm text-zinc-900 wrap-anywhere';
    for (const column of columns) {
        const name = document.createElement('dt');
        name.className = 'font-semibold';
        name.textContent = column;
        const value = document.createElement('dd');
        value.className = 'mb-1';
        value.textContent = Object.hasOwn(properties, column) ? String(properties[column]) : '–';
        list.append(name, value);
    }

    return list;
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
    const { style } = version;
    if (!look && style?.type === 'classes') {
        const classes = style.classes.map((entry) => `${entry.value}:${entry.colour.slice(1)}`);

        // A number such as `1e+21` has a sign that would be read as a space.
        return `${url}?classes=${encodeURIComponent(classes.join(','))}`;
    }
    const drawn = look ?? (style?.type === 'ramp' ? style : undefined);

    return drawn ? `${url}?min=${drawn.min}&max=${drawn.max}&ramp=${drawn.ramp}` : url;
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
