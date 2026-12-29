/** The photos of a collection as dots on a map. Dots that would cover each other become one with a number. */

import { type GeoJSONSource, Map, Marker } from 'maplibre-gl';

import { keepNorthUp, overOutline, plainMap } from '@/lib/outline-map';
import { boundsOf, type Photo, type PhotoPoints } from '@/lib/photos';

/** Closer than this, the outline of the countries says nothing any more. */
const CLOSEST = 14;

interface Taps {
    /** The photos under a tap, or none if there was nothing. */
    onPhotos: (photos: Photo[]) => void;
    /** Where a tap was. If it answers true, the tap was meant for the place and not for the photos there. */
    onPlace: (longitude: number, latitude: number) => boolean;
}

export function createPhotoMap(element: HTMLElement, points: PhotoPoints, { onPhotos, onPlace }: Taps): Map {
    const bounds = boundsOf(points);
    const map = new Map({
        container: element,
        style: overOutline(
            {
                data: {
                    type: 'geojson',
                    data: points,
                    cluster: true,
                    clusterRadius: 30,
                    clusterMaxZoom: 22,
                    maxzoom: 23,
                },
            },
            [
                {
                    id: 'photos',
                    type: 'circle',
                    source: 'data',
                    paint: {
                        'circle-color': '#1d4ed8',
                        'circle-radius': ['step', ['coalesce', ['get', 'point_count'], 1], 8, 2, 13, 10, 16, 100, 20],
                        'circle-stroke-color': '#ffffff',
                        'circle-stroke-width': 2,
                    },
                },
                {
                    id: 'counts',
                    type: 'symbol',
                    source: 'data',
                    filter: ['has', 'point_count'],
                    layout: {
                        'text-field': ['get', 'point_count_abbreviated'],
                        'text-size': 13,
                        'text-allow-overlap': true,
                    },
                    paint: { 'text-color': '#ffffff' },
                },
            ],
        ),
        ...(bounds ? { bounds } : { center: [10, 30], zoom: 0.5 }),
        fitBoundsOptions: { padding: 48, maxZoom: CLOSEST },
        ...plainMap(),
    });
    keepNorthUp(map);

    let removed = false;
    map.once('remove', () => (removed = true));
    map.on('click', async ({ point, lngLat }) => {
        const place = lngLat.wrap();
        if (onPlace(round(place.lng), round(place.lat))) {
            return;
        }
        // A finger is wider than a dot.
        const near = map.queryRenderedFeatures(
            [
                [point.x - 8, point.y - 8],
                [point.x + 8, point.y + 8],
            ],
            { layers: ['photos'] },
        )[0];
        const count = near?.properties.point_count as number | undefined;
        if (!near || !count) {
            onPhotos(near ? [near.properties as Photo] : []);
            return;
        }
        const source = map.getSource<GeoJSONSource>('data')!;
        // The dot is gone if the photos were loaded again since.
        const leaves = await source.getClusterLeaves(near.properties.cluster_id as number, count, 0).catch(() => []);
        if (removed || leaves.length === 0) {
            return;
        }
        const [west, south, east, north] = boundsOf({ type: 'FeatureCollection', features: leaves as never })!;
        const isOnePlace = east - west < 0.0002 && north - south < 0.0002;
        if (isOnePlace || map.getZoom() >= CLOSEST) {
            onPhotos(leaves.map((leaf) => leaf.properties as Photo));
        } else {
            map.fitBounds([west, south, east, north], { padding: 48, maxZoom: CLOSEST });
        }
    });

    return map;
}

export function setPhotos(map: Map, points: PhotoPoints): void {
    const source = map.getSource<GeoJSONSource>('data');
    if (source) {
        void source.setData(points);
    } else {
        // MapLibre adds the sources a frame after the map is made.
        map.once('style.load', () => setPhotos(map, points));
    }
}

/** Shows where a photo would go. The caller removes the marker. */
export function markPlace(map: Map, longitude: number, latitude: number): Marker {
    return new Marker({ color: '#b91c1c' }).setLngLat([longitude, latitude]).addTo(map);
}

/** To about 10 cm. */
function round(degrees: number): number {
    return Math.round(degrees * 1e6) / 1e6;
}
