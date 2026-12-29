import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { createLayeredMap, setLayers, type MapLayer, type MapVersion } from './dataset-map';
import { partsOf } from './map-layer';

type Handler = (request: { url: string }, abort: AbortController) => Promise<{ data: ArrayBuffer }>;

const fake = vi.hoisted(() => ({
    handlers: new Map<string, unknown>(),
    maps: [] as any[],
    popups: [] as { content: any; removed: boolean }[],
    /** The feature that a tap finds, by the start of the name of its part. */
    features: new Map<string, Record<string, unknown>>(),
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
    Popup: class {
        content: unknown;
        removed = false;
        private closed: (() => void)[] = [];
        constructor() {
            fake.popups.push(this as never);
        }
        setLngLat() {
            return this;
        }
        setDOMContent(content: unknown) {
            this.content = content;
            return this;
        }
        addTo() {
            return this;
        }
        on(_event: string, listener: () => void) {
            this.closed.push(listener);
        }
        off() {}
        getElement() {
            return { contains: () => false };
        }
        remove() {
            this.removed = true;
        }
    },
    Map: class {
        style: any;
        removed = 0;
        /** Addresses given to sources with `setTiles`, by the name of the source. */
        asked: [string, string][] = [];
        private listeners = new Map<string, ((event?: unknown) => void)[]>();
        constructor(readonly options: any) {
            this.style = options.style;
            fake.maps.push(this);
        }
        addControl() {}
        setStyle(style: any) {
            this.style = style;
        }
        /** The parts that `moveLayer` was asked to move. */
        moved: string[] = [];
        getLayersOrder() {
            return this.style.layers.map((part: any) => part.id);
        }
        moveLayer(id: string, before?: string) {
            this.moved.push(id);
            const layers = [...this.style.layers];
            const [part] = layers.splice(
                layers.findIndex((one: any) => one.id === id),
                1,
            );
            const at = before ? layers.findIndex((one: any) => one.id === before) : layers.length;
            layers.splice(at, 0, part);
            this.style = { ...this.style, layers };
        }
        getSource(name: string) {
            return this.style.sources[name]
                ? {
                      setTiles: (tiles: string[]) => {
                          this.asked.push([name, tiles[0]!]);
                          this.style.sources[name].tiles = tiles;
                      },
                  }
                : undefined;
        }
        /** A test sets this to hold tiles back, and calls `fire('idle')` to end them. */
        loaded = true;
        areTilesLoaded() {
            return this.loaded;
        }
        queryRenderedFeatures(_near: unknown, { layers }: { layers: string[] }) {
            const id = layers.find((one) => fake.features.has(one));

            return id ? [{ layer: { id }, properties: fake.features.get(id) }] : [];
        }
        project() {
            return { x: 0, y: 0 };
        }
        getCanvas() {
            return { addEventListener() {}, focus() {} };
        }
        touchZoomRotate = { disableRotation: () => {} };
        keyboard = { disableRotation: () => {} };
        on(event: string, listener: (event?: unknown) => void) {
            this.listeners.set(event, [...(this.listeners.get(event) ?? []), listener]);
        }
        once(event: string, listener: () => void) {
            this.on(event, listener);
        }
        off() {}
        fire(event: string, detail?: unknown) {
            this.listeners.get(event)?.forEach((listener) => listener(detail));
        }
        remove() {
            this.removed += 1;
            this.fire('remove');
        }
    },
}));

const raster: MapVersion = {
    version_id: 'ground',
    kind: 'raster',
    bounds: [15, 48, 16, 49],
    minzoom: 9,
    maxzoom: 11,
    range: { min: 0, max: 1 },
    ramp: true,
    classes: false,
    style: null,
    layers: [],
    complete_from: null,
};
const vector: MapVersion = {
    ...raster,
    version_id: 'places',
    kind: 'vector',
    bounds: [10, 40, 20, 50],
    minzoom: 0,
    maxzoom: 14,
    range: null,
    layers: [{ name: 'places', geometry: 'point', too_small: 0, fields: [] }],
    style: {
        type: 'vector',
        layers: [
            {
                layer: 'places',
                colour: null,
                mode: 'single',
                by: null,
                stops: [],
                label: null,
                popup: ['name'],
            },
        ],
    },
};
const step: MapVersion = { ...raster, version_id: 'rain', at: { variable: 0, step: 3 } };

const three: MapLayer[] = [
    { id: 'a', version: raster, title: 'Ground' },
    { id: 'b', version: vector, title: 'Places' },
    { id: 'c', version: step, title: 'Rain' },
];

async function open(layers: MapLayer[] = three, view?: MapVersion['bounds']) {
    const onEnded = vi.fn();
    const onLayerEnded = vi.fn();
    const map = await createLayeredMap({} as HTMLElement, layers, { view, onEnded, onLayerEnded });
    const seen = fake.maps.at(-1)!;
    /** The versions whose data is in the style, from bottom to top. */
    const drawn = () =>
        seen.style.layers
            .filter((part: any) => part.source && part.source !== 'outline')
            .map((part: any) => seen.style.sources[part.source].tiles[0].split('/')[4])
            .filter((id: string, index: number, all: string[]) => all.indexOf(id) === index);
    const tiles = (id: string) =>
        Object.values<any>(seen.style.sources)
            .flatMap((source) => source.tiles ?? [])
            .find((url: string) => url.includes(`/versions/${id}/`));
    const load = (url: string) => (fake.handlers.get(url.split(':')[0]!) as Handler)({ url }, new AbortController());
    const tap = () =>
        seen.fire('click', { lngLat: { wrap: () => ({ lng: 15.5, lat: 48.5 }) }, originalEvent: { detail: 1 } });

    return { map, seen, drawn, tiles, load, tap, onEnded, onLayerEnded };
}

/** The texts of a popup, without its markup. */
const texts = (node: any): string[] => [
    ...(node.textContent ? [node.textContent] : []),
    ...(node.children ?? []).flatMap(texts),
];

function element() {
    const made: any = {
        textContent: '',
        children: [] as any[],
        setAttribute() {},
        append: (...more: any[]) => made.children.push(...more),
        replaceChildren: (...more: any[]) => {
            made.textContent = '';
            made.children = more;
        },
    };

    return made;
}

const answer = (status: number, body = '') => vi.fn(async () => new Response(body, { status }));

beforeEach(() => {
    fake.maps.length = 0;
    fake.popups.length = 0;
    fake.features.clear();
    fake.handlers.clear();
    vi.stubGlobal('document', { createElement: element });
});
afterEach(() => vi.unstubAllGlobals());

describe('a map with several datasets', () => {
    it('draws a raster, a vector file and a time step in the given order', async () => {
        const { drawn, tiles, seen } = await open();

        expect(drawn()).toEqual(['ground', 'places', 'rain']);
        expect(tiles('rain')).toContain('?variable=0&step=3');
        // All that is shown fits.
        expect(seen.options.bounds).toEqual([
            [10, 40],
            [20, 50],
        ]);
        expect(seen.options.maxTileCacheZoomLevels).toBe(1);
    });

    it('asks for no tile of the others when one changes', async () => {
        const { map, seen, tiles, drawn } = await open();
        const others = [tiles('ground'), tiles('places')];

        setLayers(map, [three[0]!, three[1]!, { ...three[2]!, version: { ...step, at: { variable: 0, step: 4 } } }]);
        await new Promise((resolve) => setTimeout(resolve));

        expect(seen.asked).toEqual([['layer-3', expect.stringContaining('step=4')]]);
        expect([tiles('ground'), tiles('places')]).toEqual(others);
        expect(tiles('rain')).toContain('step=4');
        expect(drawn()).toEqual(['ground', 'places', 'rain']);
    });

    it('changes order and opacity without new addresses', async () => {
        const { map, seen, drawn, tiles } = await open();
        const before = [tiles('ground'), tiles('places'), tiles('rain')];

        setLayers(map, [three[1]!, { ...three[2]!, opacity: 0.5 }, three[0]!]);

        // Moved on the map itself: `setStyle` would take them off and ask for their tiles again.
        expect(seen.moved).toContain('layer-1');
        expect(drawn()).toEqual(['places', 'rain', 'ground']);
        expect([tiles('ground'), tiles('places'), tiles('rain')]).toEqual(before);
        expect(seen.style.layers.find((part: any) => part.id === 'layer-3').paint['raster-opacity']).toBe(0.5);
        expect(seen.asked).toEqual([]);
    });

    it('keeps a late change from undoing one made while the layer was hidden', async () => {
        const { map, seen, tiles } = await open();
        const at = (number: number, shown = true) => [
            three[0]!,
            three[1]!,
            { ...three[2]!, shown, version: { ...step, at: { variable: 0, step: number } } },
        ];

        seen.loaded = false;
        setLayers(map, at(4));
        setLayers(map, at(4, false));
        setLayers(map, at(5));
        seen.loaded = true;
        seen.fire('idle');
        await new Promise((resolve) => setTimeout(resolve));

        expect(tiles('rain')).toContain('step=5');
        expect(seen.asked).toEqual([]);
    });

    it('opens a saved view as it is, however close', async () => {
        const { seen } = await open(three, [16, 48, 16.01, 48.01]);

        expect(seen.options.fitBoundsOptions).toEqual({ padding: 0, maxZoom: 22 });
    });

    it('asks for nothing of a layer that is not shown', async () => {
        const many = Array.from({ length: 10 }, (_, index) => ({
            id: `${index}`,
            version: { ...raster, version_id: `v${index}` },
            title: `${index}`,
            shown: index === 4,
        }));
        const { map, seen, drawn } = await open(many);

        expect(drawn()).toEqual(['v4']);
        expect(Object.keys(seen.style.sources)).toEqual(['outline', 'layer-5']);

        setLayers(
            map,
            many.map((layer) => ({ ...layer, shown: false })),
        );
        expect(Object.keys(seen.style.sources)).toEqual(['outline']);
    });

    it.each([
        [404, 'ended'],
        [410, 'withdrawn'],
    ])('takes off only the layer whose tiles answer %i', async (status, reason) => {
        vi.stubGlobal('fetch', answer(status));
        const { map, seen, drawn, tiles, load, onEnded, onLayerEnded } = await open();
        const url = tiles('places')!;
        const handler = fake.handlers.get(url.split(':')[0]!) as Handler;

        await expect(load(url)).rejects.toThrow();
        await expect(handler({ url }, new AbortController())).rejects.toThrow();

        expect(drawn()).toEqual(['ground', 'rain']);
        expect(onLayerEnded).toHaveBeenCalledExactlyOnceWith('b', reason);
        expect(onEnded).not.toHaveBeenCalled();
        expect(seen.removed).toBe(0);
        // The page asks again with what it had, which stays off.
        setLayers(map, three);
        expect(drawn()).toEqual(['ground', 'rain']);
    });

    it('ends the whole map when two-step sign-in must be set up first', async () => {
        vi.stubGlobal('fetch', answer(403));
        const { seen, tiles, load, onEnded, onLayerEnded } = await open();

        await expect(load(tiles('places')!)).rejects.toThrow();

        expect(seen.removed).toBe(1);
        expect(onEnded).toHaveBeenCalledExactlyOnceWith('two-step');
        expect(onLayerEnded).not.toHaveBeenCalled();
        expect(fake.handlers.size).toBe(0);
    });
});

describe('a tap', () => {
    const value = (values: (number | null)[]) =>
        new Response(JSON.stringify({ inside: true, values, bands: 1 }), { status: 200 });
    const shown = () => texts(fake.popups.at(-1)!.content);

    it('shows the value of the highest layer, with its title', async () => {
        const fetch = vi.fn(async () => value([7]));
        vi.stubGlobal('fetch', fetch);
        fake.features.set('layer-2-0-point', { name: 'Vienna' });
        const { tap } = await open();

        tap();

        await vi.waitFor(() => expect(shown()).toEqual(['Rain', 'Value', '7']));
        expect(fetch).toHaveBeenCalledExactlyOnceWith(
            '/versions/rain/values/15.5/48.5?variable=0&step=3',
            expect.anything(),
        );
    });

    it('goes on to the layer below where the one above has nothing', async () => {
        vi.stubGlobal(
            'fetch',
            vi.fn(async () => value([null])),
        );
        fake.features.set('layer-2-0-point', { name: 'Vienna' });
        const { tap } = await open();

        tap();

        await vi.waitFor(() => expect(shown()).toEqual(['Places', 'name', 'Vienna']));
    });

    it('says that there is no value where no layer has one', async () => {
        vi.stubGlobal(
            'fetch',
            vi.fn(async () => value([null])),
        );
        const { tap } = await open();

        tap();

        await vi.waitFor(() => expect(shown()).toEqual(['Rain', 'Value', 'No data']));
    });

    it('does not ask a layer that is not shown', async () => {
        const fetch = vi.fn(async () => value([7]));
        vi.stubGlobal('fetch', fetch);
        fake.features.set('layer-2-0-point', { name: 'Vienna' });
        const { tap } = await open([three[0]!, three[1]!, { ...three[2]!, shown: false }]);

        tap();

        expect(shown()).toEqual(['Places', 'name', 'Vienna']);
        expect(fetch).not.toHaveBeenCalled();
    });
});

describe('a layer that is narrowed to a value', () => {
    it('draws only those shapes, each part of the file as before', () => {
        const version = { kind: 'vector', layers: [{ name: 'towns' }, { name: 'roads' }] } as MapVersion;
        const only = [{ sourceLayer: 'towns', column: 'country', value: 'Austria' }];
        const parts = partsOf({ source: 'data', version, opacity: 1, off: new Set(), only });
        const test = ['==', ['get', 'country'], 'Austria'];

        for (const part of parts) {
            const filter = (part as { filter?: unknown[] }).filter;
            const narrows = 'source-layer' in part && part['source-layer'] === 'towns';
            expect(JSON.stringify(filter ?? null).includes(JSON.stringify(test))).toBe(narrows);
        }
        expect(parts.length).toBeGreaterThan(2);
    });
});
