/** One dataset on a map: its tiles, how it is drawn, and the changes of a raster. */

import {
    addProtocol,
    type LayerSpecification,
    type Map,
    type RasterTileSource,
    removeProtocol,
    type SourceSpecification,
} from 'maplibre-gl';

import { latestOnly } from '@/lib/latest-only';
import { layerColour } from '@/lib/layer-colour';
import { readerRequest } from '@/lib/reader-requests';
import { colourOf, layerStyle } from '@/lib/style';
import type { Only, Look, MapVersion } from '@/lib/dataset-map';

/**
 * No tile is waited for longer than this. A change waits until every tile of the one before has ended, because a late
 * answer would otherwise be painted over the newer map.
 */
const SLOWEST = 60_000;

/** A transparent picture of one pixel, for a place where a raster has no tile. */
const NOTHING = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=';

interface Change {
    version: MapVersion;
    look?: Look;
    onDrawn?: () => void;
    /** The layer's `turn` when this was asked for. */
    turn?: number;
}

export interface Layer {
    /** The name of its source, which also starts the names of its parts in the style. */
    source: string;
    /** A name of its own among the layers of the map, which the caller chose. */
    id: string;
    title: string;
    /** As it is drawn now, with the style and the place in a NetCDF file that are shown. */
    version: MapVersion;
    opacity: number;
    shown: boolean;
    /** The layers of a vector file that are switched off. */
    off: ReadonlySet<string>;
    only?: Only[] | undefined;
    scheme: string;
    /** The address of the tiles that the map asks for now. */
    url: string;
    /** The changes of a raster that wait their turn. */
    queue?: (change: Change) => void;
    /** Counts the changes made past the queue, which those waiting in it must not undo. */
    turn: number;
    /** Set once it is off the map for good. */
    gone: boolean;
}

let schemes = 0;

/**
 * `refused` hears the status of every tile that the server does not give. With `timed`, no tile is waited for longer
 * than `SLOWEST`: the changes of a raster wait for those of every layer on the map.
 */
export function createLayer(
    source: string,
    id: string,
    version: MapVersion,
    title: string,
    refused: (status: number) => void,
    timed = version.kind === 'raster',
): Layer {
    // A protocol of its own lets each layer see the status of its tiles, which MapLibre does not pass on.
    const scheme = `tiles${++schemes}`;

    addProtocol(scheme, async ({ url }, abort) => {
        const response = await readerRequest(url.slice(`${scheme}://`.length), {
            // Without this, someone who must set up two-step sign-in is led to that page instead of being told.
            headers: { accept: 'application/json' },
            // The changes of a raster wait for one another, so none waits for ever for a tile.
            signal: timed ? AbortSignal.any([abort.signal, AbortSignal.timeout(SLOWEST)]) : abort.signal,
        });
        if (response.status === 204) {
            return { data: version.kind === 'raster' ? bytesOf(NOTHING) : new ArrayBuffer(0) };
        }
        if (!response.ok) {
            refused(response.status);
            throw new Error(`The tile could not be loaded: ${response.status}`);
        }

        return { data: await response.arrayBuffer() };
    });

    return {
        source,
        id,
        title,
        version,
        opacity: 1,
        shown: true,
        off: new Set(),
        scheme,
        url: tileUrl(scheme, version),
        turn: 0,
        gone: false,
    };
}

export function dropLayer(layer: Layer): void {
    layer.gone = true;
    removeProtocol(layer.scheme);
}

export function tileUrl(scheme: string, version: MapVersion, look?: Look): string {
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
        // The fields under the map change the range and the colours only, so the saved value stays hidden.
        const hidden = style?.type === 'ramp' ? style.hidden : null;
        if (hidden != null) query.push(`hidden=${encodeURIComponent(hidden)}`);
    }

    return query.length > 0 ? `${url}?${query.join('&')}` : url;
}

export function sourceOf({ version, url }: Pick<Layer, 'version' | 'url'>): SourceSpecification {
    const tiles = { tiles: [url], bounds: version.bounds, maxzoom: version.maxzoom };

    return version.kind === 'raster'
        ? // No `minzoom`: the server also draws tiles further out than the smallest overview.
          { type: 'raster', tileSize: 256, ...tiles }
        : { type: 'vector', minzoom: version.minzoom, ...tiles };
}

/** The parts of one dataset in the style of the map, from bottom to top. */
export function partsOf({
    source,
    version,
    opacity,
    off,
    only,
}: Pick<Layer, 'source' | 'version' | 'opacity' | 'off' | 'only'>): LayerSpecification[] {
    const parts: LayerSpecification[] =
        version.kind === 'raster'
            ? // Pixels stay sharp, as they are in the file.
              [{ id: source, type: 'raster', source, paint: { 'raster-resampling': 'nearest' } }]
            : vectorParts(version, source);

    return parts.map((whole) => {
        const part = narrow(whole, only);
        const faded = opacity < 1 ? fade(part, opacity) : part;

        return 'source-layer' in faded && off.has(faded['source-layer']!)
            ? ({ ...faded, layout: { ...faded.layout, visibility: 'none' } } as LayerSpecification)
            : faded;
    });
}

/** The part with the shapes that fit, if it draws a layer of the file that is narrowed. */
function narrow(part: LayerSpecification, only: Only[] = []): LayerSpecification {
    const fits = 'source-layer' in part ? only.find((one) => one.sourceLayer === part['source-layer']) : undefined;
    if (!fits) return part;
    const test = ['==', ['get', fits.column], fits.value];
    const before = 'filter' in part ? part.filter : undefined;

    return { ...part, filter: before ? ['all', before, test] : test } as LayerSpecification;
}

/** What each kind of part calls its opacity. */
const OPACITIES: Partial<Record<LayerSpecification['type'], string[]>> = {
    raster: ['raster-opacity'],
    fill: ['fill-opacity'],
    line: ['line-opacity'],
    circle: ['circle-opacity', 'circle-stroke-opacity'],
    symbol: ['text-opacity'],
};

function fade(part: LayerSpecification, opacity: number): LayerSpecification {
    const paint: Record<string, unknown> = { ...('paint' in part ? part.paint : {}) };
    for (const name of OPACITIES[part.type] ?? []) {
        paint[name] = ((paint[name] as number | undefined) ?? 1) * opacity;
    }

    return { ...part, paint } as LayerSpecification;
}

/** All areas first, then all lines, then all points, so that nothing small is covered, and all labels on top. */
function vectorParts(version: MapVersion, source: string): LayerSpecification[] {
    const each = (draw: (name: string, colour: ReturnType<typeof colourOf>, id: string) => LayerSpecification[]) =>
        version.layers.flatMap((layer, index) =>
            draw(layer.name, colourOf(layerStyle(version.style, layer.name), layerColour(index)), `${source}-${index}`),
        );

    return [
        ...each((name, colour, id) => [
            {
                id: `${id}-area`,
                type: 'fill',
                source,
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'fill-color': colour, 'fill-opacity': typeof colour === 'string' ? 0.25 : 0.6 },
            },
            {
                id: `${id}-edge`,
                type: 'line',
                source,
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'line-color': colour, 'line-width': 1 },
            },
        ]),
        ...each((name, colour, id) => [
            {
                id: `${id}-line`,
                type: 'line',
                source,
                'source-layer': name,
                filter: ['==', ['geometry-type'], 'LineString'],
                paint: { 'line-color': colour, 'line-width': 2 },
            },
        ]),
        ...each((name, colour, id) => [
            {
                id: `${id}-point`,
                type: 'circle',
                source,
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
                          id: `${source}-${index}-label`,
                          type: 'symbol',
                          source,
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

/**
 * Shows a raster as this version and these colours say. Changes of one layer are drawn one at a time, and of those
 * asked for meanwhile only the last, so that no late tile of an earlier one covers it. `onDrawn` hears of the change
 * after which nothing waits. `placeChanged` hears that another map of a NetCDF file is drawn.
 */
export function drawLayer(map: Map, layer: Layer, change: Change, placeChanged: () => void): void {
    layer.queue ??= latestOnly<Change>(
        (next) => draw(map, layer, next, placeChanged),
        (next) => next.onDrawn?.(),
    );
    layer.queue({ ...change, turn: layer.turn });
}

/** The old picture stays until the new one is there, which is when the answer resolves. */
function draw(map: Map, layer: Layer, change: Change, placeChanged: () => void): Promise<void> {
    const { version, look, turn } = change;
    const overtaken = () => turn !== layer.turn;
    if (overtaken()) return Promise.resolve();
    // A layer that is not on the map has no tiles to wait for.
    const away = layer.gone || !layer.shown;
    if (!away && !map.getSource<RasterTileSource>(layer.source)) {
        return new Promise((resolve) =>
            map.once('style.load', () => void draw(map, layer, change, placeChanged).then(resolve)),
        );
    }
    const before = layer.version.at;
    layer.version = version;
    if (before?.variable !== version.at?.variable || before?.step !== version.at?.step) {
        placeChanged();
    }

    const url = tileUrl(layer.scheme, version, look);
    if (away) {
        layer.url = url;

        return Promise.resolve();
    }
    // Asked for again, every tile would be fetched and checked a second time.
    if (url === layer.url) {
        return map.areTilesLoaded() ? Promise.resolve() : idle(map);
    }
    const ask = () => {
        if (overtaken()) return Promise.resolve();
        layer.url = url;
        map.getSource<RasterTileSource>(layer.source)?.setTiles([url]);

        return idle(map);
    };

    // Tiles on their way, such as the first ones, would otherwise arrive later and cover the new ones.
    return map.areTilesLoaded() ? ask() : idle(map).then(ask);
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

function bytesOf(base64: string): ArrayBuffer {
    return Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0)).buffer;
}
