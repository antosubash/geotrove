// Tailwind's `lg`, from which `AppLayout` puts the page beside its map.
const BESIDE = '(min-width: 64rem)';

/** Whether the page lies beside its map now, and not over the lower part of it. */
export function isBesideMap(): boolean {
    return window.matchMedia(BESIDE).matches;
}
