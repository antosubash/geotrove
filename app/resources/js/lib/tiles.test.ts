import { expect, it } from 'vite-plus/test';

import { besideOnPhone } from './tiles';

const tiles = (...kinds: string[]) =>
    kinds.map((kind, index) => ({
        id: String(index),
        type: kind.replace('!', '') as 'number' | 'bars',
        width: kind.endsWith('!') ? ('full' as const) : ('half' as const),
    }));
const beside = (...kinds: string[]) => [...besideOnPhone(tiles(...kinds))];

it('puts two numbers beside each other', () => {
    expect(beside('number', 'number', 'bars')).toEqual(['0', '1']);
    expect(beside('bars', 'number', 'number', 'number')).toEqual(['1', '2']);
    expect(beside('number', 'number', 'number', 'number')).toEqual(['0', '1', '2', '3']);
});

it('gives a number the whole row if it has no neighbour or is as wide as the page', () => {
    expect(beside()).toEqual([]);
    expect(beside('number')).toEqual([]);
    expect(beside('number', 'bars', 'number')).toEqual([]);
    expect(beside('number!', 'number', 'bars', 'bars')).toEqual([]);
});
