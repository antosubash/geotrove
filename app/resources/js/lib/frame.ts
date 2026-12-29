/** How a map frames a view or its layers, when it opens and when a story moves it. */

import type { MapVersion } from '@/lib/dataset-map';

export interface Camera {
    box: MapVersion['bounds'];
    padding: number;
    maxZoom: number;
}

/** A view that was asked for, as it is. Else the smallest box around these versions, or the world. */
export function framing(view: MapVersion['bounds'] | null | undefined, versions: MapVersion[]): Camera {
    if (view) return { box: view, padding: 0, maxZoom: 22 };
    const boxes = versions.map((version) => version.bounds);

    return {
        box:
            boxes.length === 0
                ? [-180, -60, 180, 75]
                : [
                      Math.min(...boxes.map((box) => box[0])),
                      Math.min(...boxes.map((box) => box[1])),
                      Math.max(...boxes.map((box) => box[2])),
                      Math.max(...boxes.map((box) => box[3])),
                  ],
        padding: 24,
        // A single point has no size, and would otherwise be shown as close as the map goes.
        maxZoom: Math.max(4, ...versions.map((version) => version.maxzoom)),
    };
}
