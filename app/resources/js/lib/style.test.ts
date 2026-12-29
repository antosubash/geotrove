import { describe, expect, it } from 'vite-plus/test';

import type { MapVersion } from './dataset-map';
import { colourOf, draftFrom, legendOf, payloadFrom, previewOf, type LayerStyle } from './style';

const vector: MapVersion = {
    version_id: 'v1',
    kind: 'vector',
    bounds: [15, 48, 16, 49],
    minzoom: 0,
    maxzoom: 8,
    range: null,
    ramp: false,
    classes: false,
    style: null,
    layers: [
        {
            name: 'places',
            geometry: 'point',
            too_small: 0,
            fields: [
                { name: 'name', type: 'string' },
                { name: 'people', type: 'number' },
            ],
        },
    ],
    complete_from: null,
};
const raster: MapVersion = {
    ...vector,
    kind: 'raster',
    range: { min: 150, max: 1000 },
    ramp: true,
    classes: true,
    layers: [],
};

const steps: LayerStyle = {
    layer: 'places',
    colour: '#000000',
    mode: 'steps',
    by: 'people',
    stops: [
        { value: 10, colour: '#111111', label: null },
        { value: 20, colour: '#222222', label: 'Large' },
    ],
    label: null,
    popup: [],
};

describe('draftFrom', () => {
    it('starts a raster with its own range', () => {
        expect(draftFrom(raster)).toMatchObject({ kind: 'ramp', min: '150', max: '1000', ramp: 'viridis' });
    });

    it('offers a range that can be saved for a raster with one value everywhere', () => {
        for (const value of [0, -5, 1e30]) {
            const draft = draftFrom({ ...raster, range: { min: value, max: value } });
            // The value stays at the top, where the map without a style has it.
            expect(Number(draft.max)).toBe(value);
            expect(Number(draft.min)).toBeLessThan(value);
            expect(previewOf(draft, raster)).not.toBeNull();
        }
    });

    it('offers classes for a raster whose range cannot change', () => {
        expect(draftFrom({ ...raster, range: null }).kind).toBe('classes');
    });

    it('gives back what it was made from', () => {
        const map: MapVersion = { ...vector, style: { type: 'vector', layers: [steps] } };

        expect(previewOf(draftFrom(map), map)).toEqual(map.style);
    });
});

describe('previewOf', () => {
    it('leaves out what is not filled in yet', () => {
        const draft = draftFrom(vector);
        Object.assign(draft.layers[0]!, {
            mode: 'steps',
            by: 'people',
            stops: ['30', '', 'many', '5', '30'].map((value) => ({ value, colour: '#111111', label: '' })),
        });

        const style = previewOf(draft, vector);

        expect(style?.type === 'vector' && style.layers[0]!.stops.map((stop) => stop.value)).toEqual([5, 30]);
    });

    it('draws nothing new for a range that is the wrong way round', () => {
        expect(previewOf({ ...draftFrom(raster), min: '5', max: '1' }, raster)).toBeNull();
    });
});

describe('payloadFrom', () => {
    it('sends what is not a number as typed, for the server to refuse', () => {
        expect(payloadFrom({ ...draftFrom(raster), min: '', max: '2' })).toMatchObject({ min: '', max: 2 });
    });
});

describe('colourOf and legendOf', () => {
    it('colour steps from each number on', () => {
        const value = ['get', 'people'];

        expect(colourOf(steps, '#ffffff')).toEqual([
            'case',
            ['==', ['typeof', value], 'number'],
            ['step', ['number', value, 0], '#000000', 10, '#111111', 20, '#222222'],
            '#000000',
        ]);
        expect(legendOf(steps, '#ffffff').map((entry) => entry.text)).toEqual(['Below 10', '10 and up', 'Large']);
    });

    it('keep the colour of the layer for other categories', () => {
        const categories: LayerStyle = {
            ...steps,
            mode: 'categories',
            stops: [{ value: true, colour: '#111111', label: null }],
        };

        expect(colourOf(categories, '#ffffff')).toEqual([
            'case',
            ['==', ['get', 'people'], true],
            '#111111',
            '#000000',
        ]);
    });
});
