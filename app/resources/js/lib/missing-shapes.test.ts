import { describe, expect, it } from 'vite-plus/test';

import { missingShapes } from './missing-shapes';

const layer = (too_small: number | null) => ({ name: 'a', geometry: 'polygon' as const, too_small });

describe('missingShapes', () => {
    it('says nothing when the map shows every shape', () => {
        expect(missingShapes({ layers: [layer(0)], complete_from: 3 }, 3.2)).toEqual([]);
    });

    it('says to zoom in while the map is further out than the level that holds everything', () => {
        expect(missingShapes({ layers: [layer(0)], complete_from: 3 }, 2.9)).toEqual(['Zoom in to see every shape.']);
    });

    it('says that shapes are left out even when zoomed in fully, or may be', () => {
        expect(missingShapes({ layers: [layer(0)], complete_from: null }, 20)).toEqual([
            'Some shapes may be left out of this map, however far you zoom in. The download has them all.',
        ]);
    });

    it('counts the shapes that are too small to be shown', () => {
        expect(missingShapes({ layers: [layer(2), layer(3)], complete_from: 0 }, 1)).toEqual([
            '5 shapes are too small to show on this map.',
        ]);
        expect(missingShapes({ layers: [layer(1)], complete_from: 0 }, 1)).toEqual([
            '1 shape is too small to show on this map.',
        ]);
    });

    it('tells the owner how many rows of a table are not on the map', () => {
        const table = (skipped: number) => ({ ...layer(0), skipped });
        expect(missingShapes({ layers: [table(0)], complete_from: 0 }, 1)).toEqual([]);
        expect(missingShapes({ layers: [table(1)], complete_from: 0 }, 1)).toEqual([
            '1 row has no usable coordinates and is not on the map.',
        ]);
        expect(missingShapes({ layers: [table(2), table(3)], complete_from: 0 }, 1)).toEqual([
            '5 rows have no usable coordinates and are not on the map.',
        ]);
    });

    it('does not claim that none is too small when they could not be counted', () => {
        expect(missingShapes({ layers: [layer(0), layer(null)], complete_from: 0 }, 1)).toEqual([
            'Very small shapes may not show on this map.',
        ]);
    });
});
