import { expect, test } from 'vite-plus/test';

import { systemName } from './facts';

test('a system with a code is named by it', () => {
    expect(systemName('EPSG:3035')).toBe('EPSG:3035');
});

test('a system without a code is named as its definition names it, also when that was cut short', () => {
    expect(systemName('PROJCRS["Vienna local grid",BASEGEOGCRS["MGI",')).toBe('Vienna local grid');
    expect(systemName('GEOGCS["WGS 84",DATUM["WGS_1984')).toBe('WGS 84');
    expect(
        systemName('{"$schema":"x","type":"ProjectedCRS","name":"Vienna local grid","base_crs":{"name":"MGI"}}'),
    ).toBe('Vienna local grid');
});

test('a definition without a name is called unnamed', () => {
    expect(systemName('{"type":"GeographicCRS","datum":')).toBe('Unnamed');
});
