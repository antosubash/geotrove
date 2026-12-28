/** The places that a person marks on a photo, to be covered. */

/** Left, top, right and bottom, from 0 to 1. */
export type Edges = [number, number, number, number];

/** The server takes no more at once. */
export const MOST_PLACES = 100;

/** Smaller than this was a tap, not a place. */
const LEAST = 0.004;

const inside = (value: number, most = 1) => Math.min(Math.max(value, 0), most);

/** The place between two corners, whichever way it was drawn, or `null` if it is too small to be meant. */
export function between([x, y]: [number, number], [otherX, otherY]: [number, number]): Edges | null {
    const place: Edges = [
        inside(Math.min(x, otherX)),
        inside(Math.min(y, otherY)),
        inside(Math.max(x, otherX)),
        inside(Math.max(y, otherY)),
    ];

    return place[2] - place[0] < LEAST || place[3] - place[1] < LEAST ? null : place;
}

/** A place that is added without drawing. Each lies a little apart from the one before, or it would hide it. */
export function another(count: number): Edges {
    const shift = (count % 8) * 0.05;

    return [0.4 - shift, 0.4 - shift, 0.6 - shift, 0.6 - shift];
}

/** Keeps its size, and stops at the edge of the photo. */
export function moved([left, top, right, bottom]: Edges, right_by: number, down_by: number): Edges {
    const [width, height] = [right - left, bottom - top];
    const [x, y] = [inside(left + right_by, 1 - width), inside(top + down_by, 1 - height)];

    return [x, y, Math.min(x + width, 1), Math.min(y + height, 1)];
}

/** Moves the lower right corner. */
export function resized([left, top, right, bottom]: Edges, right_by: number, down_by: number): Edges {
    return [
        left,
        top,
        Math.max(inside(right + right_by), Math.min(left + 0.01, 1)),
        Math.max(inside(bottom + down_by), Math.min(top + 0.01, 1)),
    ];
}

/** Where a place is, for a style. */
export function boxOf([left, top, right, bottom]: Edges) {
    return {
        left: `${left * 100}%`,
        top: `${top * 100}%`,
        width: `${(right - left) * 100}%`,
        height: `${(bottom - top) * 100}%`,
    };
}
