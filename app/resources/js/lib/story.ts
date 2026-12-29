/** What a story shows at each of its sections. */

import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import type { ChartPart } from '@/lib/chart';
import { framing, type Camera } from '@/lib/frame';
import type { ContentLayer, PhotoPart } from '@/lib/presentation';

/** A section as a reader gets it. */
export interface ReadSection {
    id: string;
    text: string;
    view: MapVersion['bounds'] | null;
    /** The ids of the layers that the map shows here. */
    shown: string[];
    steps: Record<string, number>;
    chart: ChartPart | null;
    photo: PhotoPart | null;
}

/**
 * The section that is read: the last whose top has passed the line. Told from where the sections are now, not from what
 * came into sight, so that a fast scroll cannot end at an earlier one.
 */
export function sectionAt(tops: number[], line: number): number {
    return Math.max(
        0,
        tops.findLastIndex((top) => top <= line),
    );
}

export function layersAt(layers: ContentLayer[], section: ReadSection | undefined): ContentLayer[] {
    if (!section) return layers;

    return layers.map((layer) => ({
        ...layer,
        shown: section.shown.includes(layer.id),
        step: section.steps[layer.id] ?? layer.step,
    }));
}

/**
 * Where the map is at a section, the same whichever way a reader got there. `layers` are those of the section. Without a
 * view and without layers, the map stays where it is.
 */
export function cameraOf(
    section: ReadSection,
    opening: MapVersion['bounds'] | null,
    layers: MapLayer[],
): Camera | null {
    const view = section.view ?? opening;
    const shown = layers.filter((layer) => layer.shown);
    const held = shown.length > 0 ? shown : layers;
    if (!view && held.length === 0) return null;

    return framing(
        view,
        held.map((layer) => layer.version),
    );
}

export const anchorOf = ({ id }: ReadSection) => `section-${id}`;

/** The place in the list, or -1. */
export function sectionOfHash(hash: string, sections: ReadSection[]): number {
    return sections.findIndex((section) => hash === `#${anchorOf(section)}`);
}
