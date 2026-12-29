/** What every map in the app shares: an outline of the countries, which comes with the app, and how it moves. */

import {
    type GeoJSONSourceSpecification,
    type LayerSpecification,
    type Map,
    NavigationControl,
    setWorkerUrl,
    type SourceSpecification,
    type StyleSpecification,
} from 'maplibre-gl';
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url';
import 'maplibre-gl/dist/maplibre-gl.css';

import outline from '@/assets/world.json';
import { t } from '@/lib/i18n';

setWorkerUrl(workerUrl);

/** A function, because the language is known only once the first page is read. */
export function plainMap() {
    return {
        // One finger scrolls the page past the map; two move the map.
        cooperativeGestures: true,
        attributionControl: false,
        // North stays up: there is no control to turn back.
        dragRotate: false,
        touchPitch: false,
        // MapLibre's own words.
        locale: {
            'FullscreenControl.Enter': t('Enter fullscreen'),
            'FullscreenControl.Exit': t('Exit fullscreen'),
            'Map.Title': t('Map'),
            'Marker.Title': t('Map marker'),
            'Popup.Close': t('Close popup'),
            'NavigationControl.ZoomIn': t('Zoom in'),
            'NavigationControl.ZoomOut': t('Zoom out'),
            'CooperativeGesturesHandler.WindowsHelpText': t('Use Ctrl + scroll to zoom the map'),
            'CooperativeGesturesHandler.MacHelpText': t('Use ⌘ + scroll to zoom the map'),
            'CooperativeGesturesHandler.MobileHelpText': t('Use two fingers to move the map'),
        },
    } as const;
}

/** The other half of `plainMap`, for a map that exists. */
export function keepNorthUp(map: Map): void {
    map.touchZoomRotate.disableRotation();
    map.keyboard.disableRotation();
    map.addControl(new NavigationControl({ showCompass: false }), 'top-right');
}

export function overOutline(
    sources: Record<string, SourceSpecification>,
    layers: LayerSpecification[],
): StyleSpecification {
    return {
        version: 8,
        sources: { outline: { type: 'geojson', data: outline as GeoJSONSourceSpecification['data'] }, ...sources },
        layers: [
            { id: 'sea', type: 'background', paint: { 'background-color': '#dbe4ea' } },
            { id: 'land', type: 'fill', source: 'outline', paint: { 'fill-color': '#f4f4f1' } },
            { id: 'borders', type: 'line', source: 'outline', paint: { 'line-color': '#a1a1aa', 'line-width': 0.8 } },
            ...layers,
        ],
    };
}
