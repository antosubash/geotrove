import { describe, expect, it } from 'vite-plus/test';

import { BASEMAPS, basemapOf, basemapParts, basemapSources, DEFAULT_BASEMAP } from './basemaps';

describe('basemaps', () => {
    it('starts on the local light outline with no outside tile server', () => {
        expect(DEFAULT_BASEMAP).toBe('outline');
        expect(basemapOf(DEFAULT_BASEMAP).external).toBe(false);
        expect(basemapOf(DEFAULT_BASEMAP).attribution).toBeNull();
    });

    it('keeps local outlines free of external tile sources', () => {
        for (const id of ['outline', 'dark'] as const) {
            const sources = basemapSources(id, { type: 'FeatureCollection', features: [] });
            expect(Object.keys(sources)).toEqual(['outline']);
            const layers = basemapParts(id);
            expect(layers.map((layer) => layer.id)).toEqual(['sea', 'land', 'borders']);
        }
    });

    it('uses darker colours for the dark outline', () => {
        const lightSea = basemapParts('outline').find((layer) => layer.id === 'sea');
        const darkSea = basemapParts('dark').find((layer) => layer.id === 'sea');
        expect(lightSea).not.toEqual(darkSea);
    });

    it('adds a raster tile source and attribution only for external basemaps', () => {
        for (const id of ['osm', 'satellite', 'terrain'] as const) {
            const entry = basemapOf(id);
            expect(entry.external).toBe(true);
            expect(entry.attribution).toBeTruthy();

            const sources = basemapSources(id, { type: 'FeatureCollection', features: [] });
            expect(sources.basemap).toBeDefined();
            expect(sources.basemap?.type).toBe('raster');

            const layers = basemapParts(id);
            expect(layers.some((layer) => layer.id === 'basemap' && layer.type === 'raster')).toBe(true);
        }
    });

    it('lists every basemap in order with a translatable name', () => {
        expect(BASEMAPS.map((entry) => entry.id)).toEqual(['outline', 'dark', 'osm', 'satellite', 'terrain']);
        for (const entry of BASEMAPS) {
            expect(entry.name.length).toBeGreaterThan(0);
        }
    });
});
