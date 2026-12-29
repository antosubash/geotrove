import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { createCatalogMap } from './catalog-map';

const fake = vi.hoisted(() => ({
    filters: new Map<string, unknown>(),
    layers: [] as { id: string }[],
    load: () => {},
}));

vi.mock('maplibre-gl/dist/maplibre-gl.css', () => ({}));
vi.mock('maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url', () => ({ default: 'worker.js' }));
vi.mock('maplibre-gl', () => ({
    setWorkerUrl: () => {},
    NavigationControl: class {},
    Map: class {
        touchZoomRotate = { disableRotation: () => {} };
        keyboard = { disableRotation: () => {} };
        private loaded = false;
        constructor(options: { style: { layers: { id: string }[] } }) {
            fake.layers = options.style.layers;
            const waiting: (() => void)[] = [];
            this.once = (_event: string, listener: () => void) => void waiting.push(listener);
            fake.load = () => {
                this.loaded = true;
                waiting.forEach((listener) => listener());
            };
        }
        once: (event: string, listener: () => void) => void;
        addControl() {}
        on() {}
        remove() {}
        getLayer(id: string) {
            return this.loaded ? fake.layers.find((layer) => layer.id === id) : undefined;
        }
        setFilter(id: string, filter: unknown) {
            fake.filters.set(id, filter);
        }
    },
}));

const outlines = { type: 'FeatureCollection' as const, features: [], total: 0 };
const marked = () => [...fake.filters.values()].map((filter) => JSON.stringify(filter));

describe('the catalog map', () => {
    beforeEach(() => fake.filters.clear());

    it('marks outlines asked for before and after the map is ready', () => {
        const map = createCatalogMap(
            {} as HTMLElement,
            outlines,
            null,
            { top: 0, right: 0, bottom: 0, left: 0 },
            () => {},
        );
        map.highlight(['one']);
        expect(marked()).toEqual([]);

        fake.load();
        expect(marked()).toHaveLength(3);
        expect(marked().every((filter) => filter.includes('"one"'))).toBe(true);

        map.highlight([]);
        expect(marked().some((filter) => filter.includes('"one"'))).toBe(false);
    });
});
