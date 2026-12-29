type Ask = () => boolean;

let ask: Ask | null = null;

// Inertia listens for Back and Forward too, and swaps the page without asking. Browsers may call the listeners of the
// window in the order they were added, so this one is added when the app loads, before Inertia's.
// The development server also runs this without a browser, to warm up, so there may be no window.
if (typeof window !== 'undefined') {
    window.addEventListener('popstate', (event) => {
        if (ask && !ask()) event.stopImmediatePropagation();
    });
}

/** Lets a page answer for Back and Forward, until the returned function is called. Saying no keeps the page. */
export function beforeBack(next: Ask): () => void {
    ask = next;
    return () => {
        if (ask === next) ask = null;
    };
}
