interface Visit {
    method: string;
    url: URL;
    only: string[];
}

/** Whether a visit of Inertia takes the page at `here` away, with whatever it was doing. */
export function leavesPage({ method, url, only }: Visit, here: string): boolean {
    // Forms on a page send and come back to it. Logging out is the one that leaves.
    if (method !== 'get') return url.pathname === '/logout';
    // Asking again for some parts of a page keeps it. Any other visit starts it anew, also one to another version
    // of the same dataset.
    return only.length === 0 || url.pathname !== new URL(here).pathname;
}
