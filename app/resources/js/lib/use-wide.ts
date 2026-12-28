import { useSyncExternalStore } from 'react';

// Tailwind's `sm`, so that scripts and classes agree on what a phone is.
const WIDE = '(min-width: 40rem)';

function follow(changed: () => void) {
    const query = window.matchMedia(WIDE);
    query.addEventListener('change', changed);

    return () => query.removeEventListener('change', changed);
}

/** Whether the window is wider than a phone's. */
export function useWide(): boolean {
    return useSyncExternalStore(follow, () => window.matchMedia(WIDE).matches);
}
