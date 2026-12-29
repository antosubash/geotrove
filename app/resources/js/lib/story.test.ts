import { describe, expect, it } from 'vite-plus/test';

import type { MapLayer, MapVersion } from './dataset-map';
import type { ContentLayer } from './presentation';
import { anchorOf, cameraOf, layersAt, sectionAt, sectionOfHash, type ReadSection } from './story';

const section = (id: string, rest: Partial<ReadSection> = {}): ReadSection => ({
    id,
    text: '',
    view: null,
    shown: [],
    steps: {},
    chart: null,
    photo: null,
    ...rest,
});

const content = (id: string): ContentLayer => ({
    id,
    version_id: id,
    title: null,
    style: null,
    opacity: 1,
    shown: true,
    variable: 0,
    step: 2,
    off: [],
});

const drawn = (id: string, bounds: MapVersion['bounds'], shown: boolean, maxzoom = 8) =>
    ({ id, title: id, shown, version: { bounds, maxzoom } }) as MapLayer;

describe('the section that is read', () => {
    it('is the last whose top has passed the reading line, however far the page jumped', () => {
        expect(sectionAt([500, 900, 1300], 300)).toBe(0);
        expect(sectionAt([-100, 200, 700], 300)).toBe(1);
        expect(sectionAt([-900, -500, -100], 300)).toBe(2);
        expect(sectionAt([300, 800], 300)).toBe(0);
    });
});

describe('the layers of a section', () => {
    it('switches on those that it names, at its time steps', () => {
        const layers = [content('a'), content('b')];
        const at = layersAt(layers, section('s', { shown: ['b'], steps: { b: 5 } }));
        expect(at.map(({ shown, step }) => [shown, step])).toEqual([
            [false, 2],
            [true, 5],
        ]);
    });

    it('leaves a story without sections as it was published', () => {
        const layers = [content('a')];
        expect(layersAt(layers, undefined)).toBe(layers);
    });
});

describe('where the map is at a section', () => {
    const layers = [drawn('a', [0, 0, 10, 10], true, 12), drawn('b', [20, 20, 30, 30], false)];

    it('is the view of the section, else the one that the story opens with', () => {
        expect(cameraOf(section('s', { view: [1, 2, 3, 4] }), [5, 6, 7, 8], layers)).toEqual({
            box: [1, 2, 3, 4],
            padding: 0,
            maxZoom: 22,
        });
        expect(cameraOf(section('s'), [5, 6, 7, 8], layers)?.box).toEqual([5, 6, 7, 8]);
    });

    it('else holds what is shown there, and without that all layers', () => {
        expect(cameraOf(section('s'), null, layers)).toEqual({ box: [0, 0, 10, 10], padding: 24, maxZoom: 12 });
        const none = layers.map((layer) => ({ ...layer, shown: false }));
        expect(cameraOf(section('s'), null, none)?.box).toEqual([0, 0, 30, 30]);
        expect(cameraOf(section('s'), null, [])).toBeNull();
    });
});

describe('the address of a section', () => {
    it('names it, and finds it again', () => {
        const sections = [section('x7'), section('k3')];
        expect(anchorOf(sections[1])).toBe('section-k3');
        expect(sectionOfHash('#section-k3', sections)).toBe(1);
        expect(sectionOfHash('#section-gone', sections)).toBe(-1);
        expect(sectionOfHash('', sections)).toBe(-1);
    });
});
