/**
 * For `ref` on a `Table`. A wide table scrolls sideways inside the box that Flux puts around it, and not every browser
 * lets a keyboard reach such a box by itself.
 */
export function scrollsByKeyboard(table: HTMLTableElement | null) {
    table?.parentElement?.setAttribute('tabindex', '0');
}
