import { describe, expect, it } from 'vite-plus/test';

import { boundsOf, facing, photos, takenAt, type PhotoPoints } from '@/lib/photos';

const at = (...places: [number, number][]): PhotoPoints => ({
    type: 'FeatureCollection',
    features: places.map((coordinates, index) => ({
        type: 'Feature',
        geometry: { type: 'Point', coordinates },
        properties: { id: String(index), name: 'a.jpg', taken_at: null, direction: null, licence: null },
    })),
});

describe('photos', () => {
    it('finds the corners of all places', () => {
        expect(boundsOf(at([16, 48], [-3, 50], [2, -8]))).toEqual([-3, -8, 16, 50]);
        expect(boundsOf(at())).toBeNull();
    });

    it('names the direction', () => {
        expect([0, 22, 23, 90, 337.4, 337.6, 360, -90].map(facing)).toEqual([
            'north',
            'north',
            'north-east',
            'east',
            'north-west',
            'north',
            'north',
            'west',
        ]);
    });

    it('keeps the hours of the camera, and text that is no time', () => {
        expect(takenAt('2024-05-31T14:03:09')).toMatch(/14:03|2:03/);
        expect(takenAt('long ago')).toBe('long ago');
    });

    it('counts', () => {
        expect([photos(1), photos(2)]).toEqual(['1 photo', '2 photos']);
    });
});
