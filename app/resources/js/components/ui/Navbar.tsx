import type { ComponentProps } from 'react';

import Anchor from './anchor';
import { cx } from './cx';

/** A row of links to the parts of a section. */
function Navbar({ className, ...props }: ComponentProps<'nav'>) {
    return <nav className={cx('flex items-center gap-0.5 py-3', className)} {...props} />;
}

function Item({ current, className, ...props }: ComponentProps<typeof Anchor> & { current?: boolean }) {
    return (
        <Anchor
            aria-current={current ? 'page' : undefined}
            className={cx(
                'relative inline-flex h-8 items-center rounded-lg px-3 text-sm font-medium hover:bg-zinc-800/5 dark:hover:bg-white/10',
                current
                    ? 'text-accent-content after:absolute after:inset-x-0 after:-bottom-3 after:h-0.5 after:bg-accent-content'
                    : 'text-zinc-500 hover:text-zinc-800 dark:text-white/80 dark:hover:text-white',
                className,
            )}
            {...props}
        />
    );
}

export default Object.assign(Navbar, { Item });
