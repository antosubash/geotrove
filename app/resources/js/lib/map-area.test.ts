import { expect, test } from 'vite-plus/test';

import { areaOf, boundsOfArea } from './map-area';

test('an area stays as it is', () => {
    expect(areaOf(-10, 36, 30, 70)).toBe('-10,36,30,70');
});

test('an area across longitude 180 has its west above its east', () => {
    expect(areaOf(170, -5, 190, 5)).toBe('170,-5,-170,5');
    expect(areaOf(-190, -5, -170, 5)).toBe('170,-5,-170,5');
});

test('an area that reaches 180 does not turn inside out', () => {
    expect(areaOf(160, 0, 180, 10)).toBe('160,0,180,10');
});

test('a whole turn or more is the whole globe', () => {
    expect(areaOf(-300, -100, 300, 100)).toBe('-180,-90,180,90');
});

test('a map fits an area across longitude 180 by counting past it', () => {
    expect(boundsOfArea('170,-5,-170,5')).toEqual([170, -5, 190, 5]);
    expect(boundsOfArea('-10,36,30,70')).toEqual([-10, 36, 30, 70]);
});
