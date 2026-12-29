import { isBesideMap } from '@/lib/beside-map';

/** How far in from each edge of a map that fills the window its data starts. On a phone `top` pixels are covered from above, and the page lies over the lower edge. */
export function clearOf(element: HTMLElement, top = 70) {
    // Held sideways, a phone has no room to spare.
    return isBesideMap() || element.clientHeight < 400
        ? { top: 40, right: 40, bottom: 40, left: 40 }
        : { top, right: 24, bottom: 48, left: 24 };
}
