import { Avatar as BaseAvatar } from '@base-ui/react/avatar';

import { cx } from './cx';

/** Two letters for a person: of the first two words of their name, or of its only word. */
export function initials(name: string): string {
    const words = name.split(' ').filter(Boolean);
    // By code point, so that no letter is cut in half.
    const [first, second] = words.map((word) => Array.from(word));
    if (!first) {
        return '';
    }

    return second ? (first[0]! + second[0]!).toUpperCase() : first[0]!.toUpperCase() + (first[1] ?? '').toLowerCase();
}

/** The initials of a person. Whoever shows it says the name beside it or as the label of its button. */
export default function Avatar({ name, size = 'base' }: { name: string; size?: 'base' | 'sm' }) {
    return (
        <BaseAvatar.Root
            aria-hidden="true"
            className={cx(
                'inline-flex shrink-0 items-center justify-center rounded-md bg-zinc-200 text-sm font-medium text-zinc-800 dark:bg-zinc-600 dark:text-white',
                size === 'sm' ? 'size-8' : 'size-10',
            )}
        >
            <BaseAvatar.Fallback>{initials(name)}</BaseAvatar.Fallback>
        </BaseAvatar.Root>
    );
}
