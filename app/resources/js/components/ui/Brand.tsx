import type { ReactNode } from 'react';

import Anchor from './anchor';
import { cx } from './cx';

export default function Brand({
    href,
    name,
    logo,
    className,
}: {
    href: string;
    name: string;
    logo: ReactNode;
    className?: string;
}) {
    return (
        <Anchor
            href={href}
            className={cx(
                'flex h-10 max-w-full items-center gap-2 font-brand text-lg font-bold text-zinc-800 dark:text-zinc-100',
                className,
            )}
        >
            {logo}
            <span className="truncate">{name}</span>
        </Anchor>
    );
}
