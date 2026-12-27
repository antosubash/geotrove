/** The outlines of datasets, drawn over the countries that come with the app. */

import { type GeoJSONSourceSpecification, Map, NavigationControl } from 'maplibre-gl';

// Also sets up MapLibre's worker.
import { countries } from '@/lib/dataset-map';
import { areaOf, boundsOfArea } from '@/lib/map-area';

export interface Outlines {
    type: 'FeatureCollection';
    features: {
        type: 'Feature';
        geometry: { type: 'Point' | 'LineString' | 'Polygon'; coordinates: unknown };
        properties: { id: string; title: string };
    }[];
    total: number;
}

export interface Found {
    id: string;
    title: string;
}

/** `area` is the `bbox` that was searched, or nothing. */
export function createCatalogMap(
    element: HTMLElement,
    outlines: Outlines,
    area: string | null,
    onPick: (found: Found[]) => void,
) {
    const map = new Map({
        container: element,
        style: {
            version: 8,
            sources: {
                ...countries.sources,
                found: { type: 'geojson', data: outlines as GeoJSONSourceSpecification['data'] },
            },
            layers: [
                ...countries.layers,
                {
                    id: 'area',
                    type: 'fill',
                    source: 'found',
                    filter: ['==', ['geometry-type'], 'Polygon'],
                    paint: { 'fill-color': '#2563eb', 'fill-opacity': 0.08 },
                },
                {
                    id: 'edge',
                    type: 'line',
                    source: 'found',
                    paint: { 'line-color': '#2563eb', 'line-width': 1.5 },
                },
                {
                    id: 'point',
                    type: 'circle',
                    source: 'found',
                    filter: ['==', ['geometry-type'], 'Point'],
                    paint: { 'circle-color': '#2563eb', 'circle-radius': 5 },
                },
            ],
        },
        // A searched area stays in view, so that searching it again finds the same.
        bounds: area ? boundsOfArea(area) : boundsOf(outlines),
        fitBoundsOptions: area ? {} : { padding: 24, maxZoom: 6 },
        cooperativeGestures: true,
        attributionControl: false,
        dragRotate: false,
        touchPitch: false,
    });
    map.touchZoomRotate.disableRotation();
    map.keyboard.disableRotation();
    map.addControl(new NavigationControl({ showCompass: false }), 'top-right');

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

    return {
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
