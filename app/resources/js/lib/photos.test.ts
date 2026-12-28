import { describe, expect, it } from 'vite-plus/test';

import { addressOf, boundsOf, doubts, facing, photos, photosIn, takenAt, type PhotoPoints } from '@/lib/photos';

const at = (...places: [number, number][]): PhotoPoints => ({
    type: 'FeatureCollection',
    features: places.map((coordinates, index) => ({
        type: 'Feature',
        geometry: { type: 'Point', coordinates },
        properties: {
            id: String(index),
            name: 'a.jpg',
            taken_at: null,
            direction: null,
            licence: null,
            state: 'cleaned',
            withheld: false,
            original: true,
            run: null,
        },
    })),
});

describe('photos', () => {
    it('finds the corners of all places', () => {
        expect(boundsOf(at([16, 48], [-3, 50], [2, -8]))).toEqual([-3, -8, 16, 50]);
        expect(boundsOf(at())).toBeNull();
    });

    it('lists the photos in the part of the map that is shown', () => {
        const names = (bounds: [number, number, number, number]) =>
            photosIn(at([16, 48], [-3, 50], [179, -8], [-179, -8]), bounds).map((photo) => photo.id);

        expect(names([0, 40, 20, 60])).toEqual(['0']);
        // A map that is moved over the date line has longitudes beyond 180.
        expect(names([170, -20, 190, 0])).toEqual(['2', '3']);
        expect(names([-190, -20, -170, 0])).toEqual(['2', '3']);
        // Zoomed out so far that the whole world fits more than once.
        expect(names([-400, -80, 400, 80])).toEqual(['0', '1', '2', '3']);
    });

    it('lists them by name, with numbers in their order', () => {
        const points = at([1, 1], [1, 1], [1, 1]);
        ['photo-10.jpg', 'photo-2.jpg', 'photo-1.jpg'].forEach((name, index) => {
            points.features[index]!.properties.name = name;
        });

        expect(photosIn(points, [0, 0, 2, 2]).map((photo) => photo.name)).toEqual([
            'photo-1.jpg',
            'photo-2.jpg',
            'photo-10.jpg',
        ]);
    });

    it('says why a photo is doubtful', () => {
        expect(doubts(['small_face', 'cut_off_face'])).toBe('A face is very small; a face is cut off at the edge.');
        expect(doubts([])).toBe('');
    });

    it('gives new copies a new address', () => {
        expect(addressOf({ id: 'a', run: 'b' }, 'small')).toBe('/images/a/small?run=b');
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
