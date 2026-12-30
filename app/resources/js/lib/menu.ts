/** Whether the menu entry that leads to `href` stands for the page at `url`. What follows a `?` does not count. */
export function isCurrent(url: string, href: string): boolean {
    const path = url.split(/[?#]/)[0]!;
    const entry = href.split(/[?#]/)[0]!;

    return path === entry || path.startsWith(`${entry}/`);
}
