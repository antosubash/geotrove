/** Background maps: local outlines by default so no outside service learns where someone looks, plus opt-in tiles. */

import type { GeoJSONSourceSpecification, LayerSpecification, SourceSpecification } from 'maplibre-gl';

import { msg } from '@/lib/i18n';

export type BasemapId = 'outline' | 'dark' | 'osm' | 'satellite' | 'terrain';

export interface Basemap {
    id: BasemapId;
    name: string;
    detail: string | null;
    external: boolean;
    attribution: string | null;
    tiles?: string[];
    maxzoom?: number;
}

export const DEFAULT_BASEMAP: BasemapId = 'outline';

export const BASEMAPS: readonly Basemap[] = [
    {
        id: 'outline',
        name: msg('Light outline'),
        detail: null,
        external: false,
        attribution: null,
    },
    {
        id: 'dark',
        name: msg('Dark outline'),
        detail: null,
        external: false,
        attribution: null,
    },
    {
        id: 'osm',
        name: msg('OpenStreetMap'),
        detail: msg('Streets'),
        external: true,
        attribution: '© OpenStreetMap contributors',
        tiles: ['https://tile.openstreetmap.org/{z}/{x}/{y}.png'],
        maxzoom: 19,
    },
    {
        id: 'satellite',
        name: msg('Satellite'),
        detail: msg('Imagery'),
        external: true,
        attribution: '© Esri',
        tiles: ['https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}'],
        maxzoom: 18,
    },
    {
        id: 'terrain',
        name: msg('Terrain'),
        detail: msg('Elevation'),
        external: true,
        attribution: '© OpenTopoMap, © OpenStreetMap contributors',
        tiles: ['https://tile.opentopomap.org/{z}/{x}/{y}.png'],
        maxzoom: 17,
    },
];

export function basemapOf(id: BasemapId): Basemap {
    return BASEMAPS.find((entry) => entry.id === id) ?? BASEMAPS[0]!;
}

export function basemapSources(
    id: BasemapId,
    outline: GeoJSONSourceSpecification['data'],
): Record<string, SourceSpecification> {
    const entry = basemapOf(id);
    if (entry.external && entry.tiles) {
        return {
            basemap: {
                type: 'raster',
                tiles: entry.tiles,
                tileSize: 256,
                maxzoom: entry.maxzoom ?? 18,
            },
        };
    }

    return { outline: { type: 'geojson', data: outline } };
}

export function basemapParts(id: BasemapId): LayerSpecification[] {
    if (id === 'dark') {
        return [
            { id: 'sea', type: 'background', paint: { 'background-color': '#0f172a' } },
            { id: 'land', type: 'fill', source: 'outline', paint: { 'fill-color': '#1e293b' } },
            { id: 'borders', type: 'line', source: 'outline', paint: { 'line-color': '#475569', 'line-width': 0.8 } },
        ];
    }

    if (basemapOf(id).external) {
        return [
            { id: 'sea', type: 'background', paint: { 'background-color': '#dbe4ea' } },
            { id: 'basemap', type: 'raster', source: 'basemap' },
        ];
    }

    return [
        { id: 'sea', type: 'background', paint: { 'background-color': '#dbe4ea' } },
        { id: 'land', type: 'fill', source: 'outline', paint: { 'fill-color': '#f4f4f1' } },
        { id: 'borders', type: 'line', source: 'outline', paint: { 'line-color': '#a1a1aa', 'line-width': 0.8 } },
    ];
}
