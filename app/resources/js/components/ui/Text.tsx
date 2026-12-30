import type { ComponentProps } from 'react';

import { cx } from './cx';

type Props = ComponentProps<'p'> & {
    size?: 'sm' | 'base' | 'lg';
    variant?: 'default' | 'strong' | 'subtle';
    /** Part of a line or of a label, where a paragraph may not stand. */
    inline?: boolean;
};

const SIZES = { sm: 'text-xs', base: 'text-sm', lg: 'text-base' };
const VARIANTS = {
    default: 'text-zinc-500 dark:text-white/70',
    strong: 'text-zinc-800 dark:text-white',
    subtle: 'text-zinc-400 dark:text-white/50',
};

export default function Text({ size = 'base', variant = 'default', inline, className, ...props }: Props) {
    const Tag = inline ? 'span' : 'p';

    return (
        <Tag
            data-variant={variant}
            className={cx('font-normal', SIZES[size], VARIANTS[variant], className)}
            {...props}
        />
    );
}
