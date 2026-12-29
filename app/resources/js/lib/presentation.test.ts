import { describe, expect, it } from 'vite-plus/test';

import type { MapVersion } from './dataset-map';
import { mapLayers, type ContentLayer } from './presentation';

const map = (version_id: string, more: Partial<MapVersion> = {}) =>
    ({ version_id, kind: 'raster', style: null, series: null, range: null, ...more }) as MapVersion;
const layer = (id: string, version_id: string, more: Partial<ContentLayer> = {}): ContentLayer => ({
    id,
    version_id,
    title: null,
    style: null,
    opacity: 1,
    shown: true,
    variable: 0,
    step: 0,
    off: [],
    ...more,
});
const sources = [{ version_id: 'v', dataset_id: 'd', title: 'Snow', number: 1, licence: 'CC0' }];

describe('mapLayers', () => {
    it('takes the title and the colours of the content, and else those of the dataset', () => {
        const saved = { type: 'ramp', min: 1, max: 2, ramp: 'grey' } as const;
        const own = { type: 'ramp', min: 3, max: 4, ramp: 'magma' } as const;
        const made = mapLayers(
            [layer('a', 'v'), layer('b', 'v', { title: 'Upper', style: own, opacity: 0.5 })],
            { v: map('v', { style: saved }) },
            sources,
        );

        expect(made.map((one) => [one.id, one.title, one.version.style, one.opacity])).toEqual([
            ['a', 'Snow', saved, 1],
            ['b', 'Upper', own, 0.5],
        ]);
    });

    it('draws the variable and time of the layer', () => {
        const style = { type: 'ramp', min: 0, max: 1, ramp: 'grey' } as const;
        const variable = (name: string) => ({
            name,
            level: null,
            title: name,
            unit: null,
            range: { min: 0, max: 9 },
            times: ['2000', '2001'],
        });
        const series = map('v', { series: [variable('rain'), variable('heat')] });
        const [made] = mapLayers(
            [
                layer('a', 'v', {
                    variable: 1,
                    step: 1,
                    style: { type: 'series', variables: [{ variable: 'heat', level: null, style }] },
                }),
            ],
            { v: series },
            sources,
        );

        expect(made!.version.at).toEqual({ variable: 1, step: 1 });
        expect(made!.version.range).toEqual({ min: 0, max: 9 });
        expect(made!.version.style).toEqual(style);
    });

    it('leaves out a layer without a map', () => {
        expect(mapLayers([layer('a', 'gone')], {}, sources)).toEqual([]);
    });
});
