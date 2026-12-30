/** What the author of a story does with its sections. */

import { newId, type ContentSection, type Draft } from '@/lib/map-draft';

/** As the server has it. */
export const MOST_SECTIONS = 50;

/** A new section, which shows what the story shows when it opens. */
export function newSection({ layers }: Draft): ContentSection {
    return {
        id: newId(),
        text: '',
        view: null,
        shown: layers.filter((layer) => layer.shown).map((layer) => layer.id),
        steps: {},
        chart: null,
        photo: null,
    };
}

/**
 * Without what belongs to a layer that is not there any more: the server would refuse its id, and a chart of a dataset
 * that was taken off the story would still show its numbers to readers. `before` is the draft as it was, because a chart
 * can also be of a dataset that was never on the map, such as a table.
 */
export function withoutGoneLayers(draft: Draft, before: Draft): Draft {
    if (!draft.sections) return draft;
    const there = new Set(draft.layers.map((layer) => layer.id));
    const versions = new Set(draft.layers.map((layer) => layer.version_id));
    const taken = new Set(before.layers.map((layer) => layer.version_id).filter((version) => !versions.has(version)));

    return {
        ...draft,
        sections: draft.sections.map((section) => ({
            ...section,
            shown: section.shown.filter((id) => there.has(id)),
            steps: Object.fromEntries(Object.entries(section.steps).filter(([id]) => there.has(id))),
            chart: section.chart && !taken.has(section.chart.version_id) ? section.chart : null,
        })),
    };
}

export const chartsOf = ({ sections = [] }: Draft) => sections.filter((section) => section.chart).length;

/** The first words of a text without its marks, to tell one section from another in a list. */
export function firstWords(text: string): string {
    const line = text.split('\n').find((line) => line.trim() !== '') ?? '';

    return line
        .replace(/^[\s#>*+-]+/, '')
        .replace(/[*_]/g, '')
        .slice(0, 60);
}
