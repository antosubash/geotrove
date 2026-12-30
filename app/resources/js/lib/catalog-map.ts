/** The outlines of datasets, drawn over the countries that come with the app. */

import { type FilterSpecification, type GeoJSONSourceSpecification, Map, type PaddingOptions } from 'maplibre-gl';

import { areaOf, boundsOfArea } from '@/lib/map-area';
import { keepNorthUp, overOutline, plainMap } from '@/lib/outline-map';

export interface Outlines {
    type: 'FeatureCollection';
    features: {
        type: 'Feature';
        geometry: { type: 'Point' | 'LineString' | 'Polygon'; coordinates: unknown };
        properties: Found;
    }[];
    total: number;
}

export interface Found {
    id: string;
    title: string;
    /** The start of its description. */
    excerpt: string;
}

// Another colour and a thicker line, so that it does not rest on colour alone.
const MARK = '#ea580c';

/** The outlines of these datasets, and with `shape` only those of one kind of shape. */
function only(ids: string[], shape?: 'Polygon' | 'Point'): FilterSpecification {
    const these: FilterSpecification = ['in', ['get', 'id'], ['literal', ids]];

    return shape ? ['all', ['==', ['geometry-type'], shape], these] : these;
}

const MARKS = [
    ['marked-area', 'Polygon'],
    ['marked-edge', undefined],
    ['marked-point', 'Point'],
] as const;

/** `area` is the `bbox` that was searched, or nothing. The outlines stay `clear` of what lies over the edges. */
export function createCatalogMap(
    element: HTMLElement,
    outlines: Outlines,
    area: string | null,
    clear: PaddingOptions,
    onPick: (found: Found[]) => void,
) {
    const map = new Map({
        container: element,
        style: overOutline({ data: { type: 'geojson', data: outlines as GeoJSONSourceSpecification['data'] } }, [
            {
                id: 'area',
                type: 'fill',
                source: 'data',
                filter: ['==', ['geometry-type'], 'Polygon'],
                paint: { 'fill-color': '#2563eb', 'fill-opacity': 0.08 },
            },
            {
                id: 'edge',
                type: 'line',
                source: 'data',
                paint: { 'line-color': '#2563eb', 'line-width': 1.5 },
            },
            {
                id: 'point',
                type: 'circle',
                source: 'data',
                filter: ['==', ['geometry-type'], 'Point'],
                paint: { 'circle-color': '#2563eb', 'circle-radius': 5 },
            },
            // Drawn last, so that a marked outline lies over the others.
            {
                id: 'marked-area',
                type: 'fill',
                source: 'data',
                filter: only([], 'Polygon'),
                paint: { 'fill-color': MARK, 'fill-opacity': 0.12 },
            },
            {
                id: 'marked-edge',
                type: 'line',
                source: 'data',
                filter: only([]),
                paint: { 'line-color': MARK, 'line-width': 3.5 },
            },
            {
                id: 'marked-point',
                type: 'circle',
                source: 'data',
                filter: only([], 'Point'),
                paint: { 'circle-color': MARK, 'circle-radius': 8 },
            },
        ]),
        // A searched area stays in view, so that searching it again finds the same.
        bounds: area ? boundsOfArea(area) : boundsOf(outlines),
        fitBoundsOptions: area ? {} : { padding: clear, maxZoom: 6 },
        ...plainMap(),
        // It lies beside the page or behind it, so nobody has to scroll past it.
        cooperativeGestures: false,
    });
    keepNorthUp(map);

    map.on('click', ({ point }) => {
        // A finger is not exact.
        const around = map.queryRenderedFeatures(
            [
                [point.x - 6, point.y - 6],
                [point.x + 6, point.y + 6],
            ],
            { layers: ['area', 'edge', 'point'] },
        );
        const found = around.map((feature) => feature.properties as Found);
        onPick([...new globalThis.Map(found.map((dataset) => [dataset.id, dataset])).values()]);
    });

    let marked: string[] = [];
    const mark = () => {
        for (const [layer, shape] of MARKS) {
            // Until the style is read there is no layer to change.
            if (map.getLayer(layer)) {
                map.setFilter(layer, only(marked, shape));
            }
        }
    };
    map.once('load', mark);

    return {
        highlight: (ids: string[]) => {
            marked = ids;
            mark();
        },
        focus: () => map.getCanvas().focus({ preventScroll: true }),
        remove: () => map.remove(),
        area: () => {
            const view = map.getBounds();

            return areaOf(view.getWest(), view.getSouth(), view.getEast(), view.getNorth());
        },
    };
}

/** The box around all outlines, or the world if there are none. */
function boundsOf({ features }: Outlines): [number, number, number, number] {
    const all = features.flatMap(({ geometry }) => {
        const numbers = [geometry.coordinates].flat(3) as number[];

        return Array.from({ length: numbers.length / 2 }, (_, i) => [numbers[2 * i], numbers[2 * i + 1]] as const);
    });
    if (all.length === 0) {
        return [-160, -55, 160, 70];
    }

    return all.reduce<[number, number, number, number]>(
        ([west, south, east, north], [x, y]) => [
            Math.min(west, x),
            Math.min(south, y),
            Math.max(east, x),
            Math.max(north, y),
        ],
        [180, 90, -180, -90],
    );
}
