import { tileUrl } from '@/lib/map-layer';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import {
    applyStyle,
    createDatasetMap,
    datasetStyle,
    drawLatest,
    hideLayers,
    setBasemap,
    setOpacity,
    type MapVersion,
} from './dataset-map';

type Handler = (request: { url: string }, abort: AbortController) => Promise<{ data: ArrayBuffer }>;

const fake = vi.hoisted(() => ({
    handlers: new Map<string, unknown>(),
    maps: [] as {
        style?: any;
        options: any;
        removed: number;
        tiles: string[];
        loaded: boolean;
        drawn: boolean;
        load: () => void;
        idle: () => void;
    }[],
}));

vi.mock('maplibre-gl/dist/maplibre-gl.css', () => ({}));
vi.mock('maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url', () => ({ default: 'worker.js' }));
vi.mock('maplibre-gl', () => ({
    addProtocol: (name: string, handler: unknown) => fake.handlers.set(name, handler),
    removeProtocol: (name: string) => fake.handlers.delete(name),
    setWorkerUrl: () => {},
    NavigationControl: class {},
    FullscreenControl: class {},
    ScaleControl: class {},
    Map: class {
        removed = 0;
        loaded = true;
        private loading: (() => void)[] = [];
        tiles: string[] = [];
        private removal: (() => void)[] = [];
        constructor(readonly options: any) {
            fake.maps.push(this);
        }
        addControl() {}
        style: any;
        getCanvas() {
            return { addEventListener() {} };
        }
        setStyle(style: any) {
            this.style = style;
            this.tiles = style.sources.data.tiles;
        }
        touchZoomRotate = { disableRotation: () => {} };
        keyboard = { disableRotation: () => {} };
        private idling = new Set<() => void>();
        on(event: string, listener: () => void) {
            if (event === 'idle') this.idling.add(listener);
        }
        off(_event: string, listener: () => void) {
            this.idling.delete(listener);
        }
        /** Every tile asked for has ended, and the map is drawn. */
        idle() {
            [...this.idling].forEach((listener) => listener());
        }
        /** As after the first tiles, unless a test says otherwise. */
        drawn = true;
        once(event: string, listener: () => void) {
            (event === 'style.load' ? this.loading : this.removal).push(listener);
        }
        areTilesLoaded() {
            return this.drawn;
        }
        load() {
            this.loaded = true;
            this.loading.splice(0).forEach((listener) => listener());
        }
        getSource() {
            return this.loaded ? { setTiles: (tiles: string[]) => (this.tiles = tiles) } : undefined;
        }
        remove() {
            this.removed += 1;
            this.removal.forEach((listener) => listener());
        }
    },
}));

const raster: MapVersion = {
    version_id: 'v1',
    kind: 'raster',
    bounds: [15, 48, 16, 49],
    minzoom: 9,
    maxzoom: 11,
    range: { min: 150, max: 1000 },
    ramp: true,
    classes: true,
    style: null,
    layers: [],
    complete_from: null,
};
const vector: MapVersion = {
    ...raster,
    kind: 'vector',
    minzoom: 0,
    range: null,
    ramp: false,
    layers: [
        { name: 'places', geometry: 'point', too_small: 0, fields: [] },
        { name: 'countries', geometry: 'polygon', too_small: 0, fields: [] },
    ],
};

async function open(version: MapVersion, onEnded = vi.fn()) {
    const map = await createDatasetMap({} as HTMLElement, version, { onEnded });
    const seen = fake.maps.at(-1)!;
    const scheme = seen.options.style.sources.data.tiles[0].split(':')[0];
    // Kept, as requests that are under way keep it after the map is gone.
    const handler = fake.handlers.get(scheme) as Handler;
    const load = (path: string) => handler({ url: `${scheme}://${path}` }, new AbortController());

    return { map, seen, load, onEnded };
}

const answer = (status: number, body = '') =>
    vi.fn(async (_url: string, _init?: RequestInit) => new Response(status === 204 ? null : body, { status }));

beforeEach(() => {
    fake.maps.length = 0;
    fake.handlers.clear();
});
beforeEach(() => vi.stubGlobal('document', { createElement: () => ({}) }));
afterEach(() => vi.unstubAllGlobals());

describe('createDatasetMap', () => {
    it('asks for tiles by their path on this site', async () => {
        const fetch = answer(200, 'tile');
        vi.stubGlobal('fetch', fetch);
        const { load } = await open(raster);

        const { data } = await load('/versions/v1/raster/9/1/2');

        expect(fetch.mock.calls[0]![0]).toBe('/versions/v1/raster/9/1/2');
        expect(new TextDecoder().decode(data)).toBe('tile');
    });

    it('removes the map and says that access ended when a tile is not found', async () => {
        vi.stubGlobal('fetch', answer(404));
        const { seen, load, onEnded } = await open(raster);

        await expect(load('/versions/v1/raster/9/1/2')).rejects.toThrow();
        await expect(load('/versions/v1/raster/9/1/3')).rejects.toThrow();

        expect(seen.removed).toBe(1);
        expect(onEnded).toHaveBeenCalledTimes(1);
        expect(onEnded).toHaveBeenCalledWith('ended');
    });

    it('removes the map and says so when the version was withdrawn', async () => {
        vi.stubGlobal('fetch', answer(410));
        const { seen, load, onEnded } = await open(raster);

        await expect(load('/versions/v1/raster/9/1/2')).rejects.toThrow();

        expect(seen.removed).toBe(1);
        expect(onEnded).toHaveBeenCalledWith('withdrawn');
    });

    it('removes the map and says so when two-step sign-in must be set up first', async () => {
        const asked = answer(403);
        vi.stubGlobal('fetch', asked);
        const { seen, load, onEnded } = await open(raster);

        await expect(load('/versions/v1/raster/9/1/2')).rejects.toThrow();

        expect(seen.removed).toBe(1);
        expect(onEnded).toHaveBeenCalledWith('two-step');
        // Otherwise the server leads to the page for it, and the map would stay empty.
        expect(asked.mock.calls[0]![1]).toMatchObject({ headers: { accept: 'application/json' } });
    });

    it('changes nothing for a place without a tile', async () => {
        vi.stubGlobal('fetch', answer(204));
        const rasterMap = await open(raster);
        const vectorMap = await open(vector);

        // A raster needs a picture, if an empty one. A vector tile may be nothing at all.
        expect((await rasterMap.load('/t')).data.byteLength).toBeGreaterThan(0);
        expect((await vectorMap.load('/t')).data.byteLength).toBe(0);
        expect(rasterMap.seen.removed + vectorMap.seen.removed).toBe(0);
        expect(rasterMap.onEnded).not.toHaveBeenCalled();
    });

    it('keeps the map when the server fails for another reason', async () => {
        vi.stubGlobal('fetch', answer(503));
        const { seen, load, onEnded } = await open(raster);

        await expect(load('/t')).rejects.toThrow();

        expect(seen.removed).toBe(0);
        expect(onEnded).not.toHaveBeenCalled();
    });

    it('asks for raster tiles in the chosen colours', async () => {
        const { map, seen } = await open(raster);

        drawLatest(map, raster, { min: 200, max: 300.5, ramp: 'magma' });

        expect(seen.tiles[0]).toMatch(/\/versions\/v1\/raster\/\{z\}\/\{x\}\/\{y\}\?min=200&max=300\.5&ramp=magma$/);
    });

    it('keeps colours that are chosen before the map has its sources', async () => {
        const { map, seen } = await open(raster);
        seen.loaded = false;

        drawLatest(map, raster, { min: 200, max: 300, ramp: 'magma' });
        drawLatest(map, raster, { min: 200, max: 300, ramp: 'grey' });
        seen.load();
        await drawnBy(seen);

        expect(seen.tiles[0]).toContain('ramp=grey');
    });

    it('waits for the tiles of one choice before it asks for the next, so that no late one covers it', async () => {
        const { map, seen } = await open(raster);
        const drawn = vi.fn();

        drawLatest(map, raster, { min: 200, max: 300, ramp: 'magma' });
        drawLatest(map, raster, { min: 200, max: 300, ramp: 'grey' }, drawn);
        expect(seen.tiles[0]).toContain('ramp=magma');
        await drawnBy(seen);
        expect(seen.tiles[0]).toContain('ramp=grey');
        expect(drawn).not.toHaveBeenCalled();
        await drawnBy(seen);
        expect(drawn).toHaveBeenCalledOnce();
    });

    it('lets tiles that are still on their way arrive before it asks for others', async () => {
        const { map, seen } = await open(raster);
        // The first tiles, or those of a place just moved to.
        seen.drawn = false;

        drawLatest(map, raster, { min: 200, max: 300, ramp: 'magma' });
        expect(seen.tiles).toEqual([]);
        seen.drawn = true;
        await drawnBy(seen);
        expect(seen.tiles[0]).toContain('ramp=magma');
    });

    it('does not ask again for the tiles that the map already has', async () => {
        const { map, seen } = await open(raster);
        const drawn = vi.fn();

        drawLatest(map, raster, undefined, drawn);
        await new Promise((resolve) => setTimeout(resolve));

        expect(seen.tiles).toEqual([]);
        expect(drawn).toHaveBeenCalledOnce();
    });
});

/** Ends the tiles that are asked for, and lets what waited for them go on. */
async function drawnBy(seen: { idle: () => void }) {
    await new Promise((resolve) => setTimeout(resolve));
    seen.idle();
    await new Promise((resolve) => setTimeout(resolve));
}

describe('a saved style', () => {
    it('is what raster tiles are first asked for in', async () => {
        const ramp = datasetStyle({ ...raster, style: { type: 'ramp', min: 2, max: 3, ramp: 'grey' } }, 'tiles1');
        const classes = datasetStyle(
            { ...raster, style: { type: 'classes', classes: [{ value: 1e21, colour: '#1f77b4', label: null }] } },
            'tiles1',
        );

        expect(ramp.sources.data).toMatchObject({ tiles: [expect.stringContaining('?min=2&max=3&ramp=grey')] });
        expect(classes.sources.data).toMatchObject({ tiles: [expect.stringContaining('?classes=1e%2B21%3A1f77b4')] });
    });

    it('leaves a hidden value out of the tiles, also while the colours are changed', () => {
        const style = { type: 'ramp' as const, min: 2, max: 3, ramp: 'grey' as const, hidden: -128 };
        const hidden = datasetStyle({ ...raster, style }, 'tiles1');

        expect(hidden.sources.data).toMatchObject({ tiles: [expect.stringContaining('ramp=grey&hidden=-128')] });
        expect(tileUrl('tiles1', { ...raster, style }, { min: 1, max: 2, ramp: 'magma' })).toContain(
            '?min=1&max=2&ramp=magma&hidden=-128',
        );
    });

    it('draws a preview without saying that the saved one changed', async () => {
        const { map, seen } = await open(raster);

        applyStyle(map, raster, { type: 'ramp', min: 1, max: 2, ramp: 'magma' });

        expect(seen.tiles[0]).toContain('?min=1&max=2&ramp=magma');
    });

    it('writes a label above the shapes of its layer only', () => {
        const style = datasetStyle(
            {
                ...vector,
                style: {
                    type: 'vector',
                    layers: [
                        {
                            layer: 'places',
                            colour: '#000000',
                            mode: 'single',
                            by: null,
                            stops: [],
                            label: 'name',
                            popup: [],
                        },
                    ],
                },
            },
            'tiles1',
        );

        expect(style.layers.at(-1)).toMatchObject({ type: 'symbol', 'source-layer': 'places' });
        expect(style.layers.filter((layer) => layer.type === 'symbol')).toHaveLength(1);
    });
});

describe('datasetStyle', () => {
    it('shows a raster with its own pixels, also zoomed out past its overviews', () => {
        const style = datasetStyle(raster, 'tiles1');

        expect(style.sources.data).toMatchObject({ type: 'raster', tileSize: 256, maxzoom: 11, bounds: raster.bounds });
        expect(style.sources.data).not.toHaveProperty('minzoom');
    });

    it('draws every layer of a vector file, areas below points', () => {
        const style = datasetStyle(vector, 'tiles1');
        const drawn = style.layers.flatMap((layer) => ('source-layer' in layer ? [layer['source-layer']] : []));

        expect(style.sources.data).toMatchObject({ type: 'vector', minzoom: 0, maxzoom: 11 });
        expect(new Set(drawn)).toEqual(new Set(['places', 'countries']));
        const types = style.layers.slice(3).map((layer) => layer.type);
        expect(types.lastIndexOf('fill')).toBeLessThan(types.indexOf('circle'));
    });
});

describe('the outline of the countries', () => {
    it('holds only closed rings, or MapLibre draws none of it', async () => {
        const { default: outline } = await import('@/assets/world.json');

        for (const polygon of outline.geometry.coordinates) {
            for (const ring of polygon) {
                expect(ring.length).toBeGreaterThanOrEqual(4);
                expect(ring.at(-1)).toEqual(ring[0]);
            }
        }
    });
});

describe('hideLayers', () => {
    const drawn = (style: any) =>
        style.layers
            .filter((layer: any) => layer.source === 'data' && layer.layout?.visibility !== 'none')
            .map((layer: any) => layer['source-layer']);

    it('takes every part of a layer off the map, and puts it back', async () => {
        const { map, seen } = await open(vector);

        hideLayers(map, vector, ['countries']);
        expect([...new Set(drawn(seen.style))]).toEqual(['places']);

        hideLayers(map, vector, []);
        expect(new Set(drawn(seen.style))).toEqual(new Set(['places', 'countries']));
    });

    it('keeps a layer off the map when the style changes', async () => {
        const { map, seen } = await open(vector);
        hideLayers(map, vector, ['places']);

        applyStyle(map, vector, {
            type: 'layers',
            layers: [{ name: 'places', colour: '#000000', label: 'name' }],
        } as never);

        expect([...new Set(drawn(seen.style))]).toEqual(['countries']);
    });
});

describe('setBasemap', () => {
    it('switches between local outlines and external basemaps while keeping dataset tiles', async () => {
        const { map, seen } = await open(raster);

        setBasemap(map, 'satellite');
        expect(seen.style.sources.basemap?.type).toBe('raster');
        expect(seen.style.sources.data).toBeDefined();
        expect(seen.style.layers.some((layer: any) => layer.id === 'basemap')).toBe(true);

        setBasemap(map, 'dark');
        expect(seen.style.sources.basemap).toBeUndefined();
        expect(seen.style.sources.outline).toBeDefined();
        expect(seen.style.sources.data).toBeDefined();
    });
});

describe('setOpacity', () => {
    it('changes raster opacity and clamps out-of-range values', async () => {
        const { map, seen } = await open(raster);

        setOpacity(map, 0.5);
        const layer = seen.style.layers.find((part: any) => part.id === 'data');
        expect(layer.paint['raster-opacity']).toBe(0.5);

        setOpacity(map, 2);
        const full = seen.style.layers.find((part: any) => part.id === 'data');
        expect(full.paint['raster-opacity']).toBeUndefined();
    });
});
