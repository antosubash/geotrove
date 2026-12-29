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

/** Without what names a layer that is not there any more, which the server would refuse. */
export function withoutGoneLayers(draft: Draft): Draft {
    if (!draft.sections) return draft;
    const there = new Set(draft.layers.map((layer) => layer.id));

    return {
        ...draft,
        sections: draft.sections.map((section) => ({
            ...section,
            shown: section.shown.filter((id) => there.has(id)),
            steps: Object.fromEntries(Object.entries(section.steps).filter(([id]) => there.has(id))),
        })),
    };
}

/** The first words of a text without its marks, to tell one section from another in a list. */
export function firstWords(text: string): string {
    const line = text.split('\n').find((line) => line.trim() !== '') ?? '';

    return line.replace(/^[\s#>*+-]+/, '').slice(0, 60);
}
