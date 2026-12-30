import { describe, expect, it } from 'vite-plus/test';

import type { Draft } from './map-draft';
import { firstWords, newSection, withoutGoneLayers } from './story-draft';

const layer = (id: string, shown: boolean) => ({
    id,
    version_id: id,
    title: null,
    style: null,
    opacity: 1,
    shown,
    variable: 0,
    step: 0,
    off: [],
});
const draft: Draft = { title: 'Rain', summary: '', view: null, layers: [layer('a', true), layer('b', false)] };

describe('a section of a story', () => {
    it('starts with the layers that the story opens with', () => {
        expect(newSection(draft).shown).toEqual(['a']);
        expect(newSection(draft).id).not.toBe(newSection(draft).id);
    });

    it('forgets a layer that is taken off the story', () => {
        const section = { ...newSection(draft), shown: ['a', 'b'], steps: { a: 1, b: 2 } };
        const next = withoutGoneLayers({ ...draft, layers: [layer('b', true)], sections: [section] }, draft);
        expect(next.sections![0]!.shown).toEqual(['b']);
        expect(next.sections![0]!.steps).toEqual({ b: 2 });
        expect(withoutGoneLayers(draft, draft)).toBe(draft);
    });

    it('loses its chart with the dataset of it', () => {
        const chart = { id: 'c', version_id: 'a', question: {} };
        const section = { ...newSection(draft), chart };
        const of = (layers: Draft['layers']) => withoutGoneLayers({ ...draft, layers, sections: [section] }, draft);
        expect(of(draft.layers).sections![0]!.chart).toBe(chart);
        expect(of([layer('b', true)]).sections![0]!.chart).toBeNull();
    });

    it('keeps a chart of a dataset that was never on its map', () => {
        const chart = { id: 'c', version_id: 'table', question: {} };
        const section = { ...newSection(draft), chart };
        const before = { ...draft, sections: [section] };
        const next = { ...before, layers: [layer('b', true)] };
        expect(withoutGoneLayers(next, before).sections![0]!.chart).toBe(chart);
    });

    it('is named after its first words', () => {
        expect(firstWords('\n## The dry spring\n\nIt began')).toBe('The dry spring');
        expect(firstWords('')).toBe('');
    });
});
