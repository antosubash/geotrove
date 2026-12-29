/** Changes to a map follow one another, never side by side. */

/**
 * Draws one change at a time. What is asked for meanwhile waits, and only the last of it is drawn, so that a fast
 * move ends where it was meant to. `onSettled` hears of the change after which nothing waits.
 */
export function latestOnly<T>(draw: (value: T) => Promise<void>, onSettled: (value: T) => void): (value: T) => void {
    let busy = false;
    let waiting: { value: T } | undefined;

    const run = async (value: T) => {
        busy = true;
        try {
            await draw(value);
        } finally {
            const next = waiting;
            waiting = undefined;
            busy = false;
            if (next) {
                void run(next.value);
            } else {
                onSettled(value);
            }
        }
    };

    return (value) => {
        if (busy) {
            waiting = { value };
        } else {
            void run(value);
        }
    };
}
