import { describe, expect, test } from 'vite-plus/test';

import { chosenIn, columnOf, columnsLike, narrowed, pruned, usedIn, type Choice } from '@/lib/choice';
import type { MapLayer } from '@/lib/dataset-map';
import type { Draft } from '@/lib/map-draft';

const choice: Choice = {
    id: 'c',
    title: 'Country',
    values: ['Austria', 'Nowhere '],
    version_id: 'a',
    columns: [{ version_id: 'a', layer: 2, column: 'country' }],
};
const tables = {
    a: [
        { layer: 1, name: 'towns', columns: [{ name: 'people', type: 'integer' as const }] },
        { layer: 2, name: 'roads', columns: [{ name: 'country', type: 'text' as const }] },
    ],
};
const chart = (version_id: string, layer?: number) => ({
    id: 'x',
    type: 'bars' as const,
    title: null,
    width: 'half' as const,
    text: '',
    chart: { id: 'y', version_id, question: { layer, group_by: ['country'] } },
});
const draft = (more: Partial<Draft>): Draft => ({ title: 't', summary: '', layers: [], view: null, ...more });
const layer = (version_id: string) =>
    ({
        id: version_id,
        title: '',
        version: { version_id, layers: [{ name: 'towns' }, { name: 'roads' }] },
    }) as MapLayer;

describe('the choice of a dashboard', () => {
    test('has a column for a table, and a question without a layer is about the first', () => {
        expect(columnOf(choice, 'a', 2)).toBe('country');
        expect(columnOf(choice, 'a', undefined)).toBeUndefined();
    });

    test('narrows the layer of the file that has the column, and no other', () => {
        const [one, other] = narrowed([layer('a'), layer('b')], choice, 'Austria');

        expect(one!.only).toEqual([{ sourceLayer: 'roads', column: 'country', value: 'Austria' }]);
        expect(other!.only).toBeUndefined();
        expect(narrowed([layer('a')], choice, null)[0]!.only).toBeUndefined();
    });

    test('takes from the address only what the list holds, with its spaces', () => {
        expect(chosenIn('?choice=Nowhere%20', choice)).toBe('Nowhere ');
        expect(chosenIn('?choice=Spain', choice)).toBeNull();
        expect(chosenIn('?choice=Austria', null)).toBeNull();
    });

    test('offers each table that is shown, with its columns of text', () => {
        const shown = draft({
            tiles: [chart('a', 2), chart('a', 2)],
            layers: [{ version_id: 'a' }] as Draft['layers'],
        });

        expect(usedIn(shown, tables)).toEqual([
            { version_id: 'a', layer: 2, name: 'roads', columns: ['country'] },
            { version_id: 'a', layer: 1, name: 'towns', columns: [] },
        ]);
        expect(columnsLike(usedIn(shown, tables), 'country')).toEqual([
            { version_id: 'a', layer: 2, column: 'country' },
        ]);
    });

    test('loses the columns of what was taken off the dashboard', () => {
        expect(pruned(draft({ choice, tiles: [] })).choice!.columns).toEqual([]);
        const kept = draft({ choice, tiles: [chart('a', 2)] });
        expect(pruned(kept)).toBe(kept);
    });
});
