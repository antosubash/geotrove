/** What a story shows at each of its sections. */

import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import type { ChartPart } from '@/lib/chart';
import type { ContentLayer } from '@/lib/presentation';

/** A section as a reader gets it. */
export interface ReadSection {
    id: string;
    text: string;
    view: MapVersion['bounds'] | null;
    /** The ids of the layers that the map shows here. */
    shown: string[];
    steps: Record<string, number>;
    chart: ChartPart | null;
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

export interface Camera {
    box: MapVersion['bounds'];
    padding: number;
    maxZoom: number;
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
    if (view) return { box: view, padding: 0, maxZoom: 22 };
    const shown = layers.filter((layer) => layer.shown);
    const held = shown.length > 0 ? shown : layers;
    if (held.length === 0) return null;
    const boxes = held.map((layer) => layer.version.bounds);

    return {
        box: [
            Math.min(...boxes.map((box) => box[0])),
            Math.min(...boxes.map((box) => box[1])),
            Math.max(...boxes.map((box) => box[2])),
            Math.max(...boxes.map((box) => box[3])),
        ],
        padding: 24,
        // As the map does when it opens: a single point would otherwise be shown as close as it goes.
        maxZoom: Math.max(4, ...held.map((layer) => layer.version.maxzoom)),
    };
}

export const anchorOf = ({ id }: ReadSection) => `section-${id}`;

/** The place in the list, or -1. */
export function sectionOfHash(hash: string, sections: ReadSection[]): number {
    return sections.findIndex((section) => hash === `#${anchorOf(section)}`);
}
