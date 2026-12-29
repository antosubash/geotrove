import { createContext, useContext, useSyncExternalStore } from 'react';

// Tailwind's `lg`, from which `AppLayout` puts the page beside its map.
const BESIDE = '(min-width: 64rem)';

/** Whether the page lies beside its map now, and not over the lower part of it. */
export function isBesideMap(): boolean {
    return window.matchMedia(BESIDE).matches;
}

function follow(changed: () => void) {
    const query = window.matchMedia(BESIDE);
    query.addEventListener('change', changed);

    return () => query.removeEventListener('change', changed);
}

/** The same, for what has to change with it. */
export function useBesideMap(): boolean {
    return useSyncExternalStore(follow, isBesideMap);
}

/** Set by `AppLayout` around a page that has a map. */
export const InPanel = createContext(false);

/** Whether this part stands in the narrow panel beside a map, or in the sheet over it. */
export function useInPanel(): boolean {
    return useContext(InPanel);
}
