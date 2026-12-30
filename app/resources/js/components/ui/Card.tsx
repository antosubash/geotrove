import type { ComponentProps } from 'react';

import { cx } from './cx';

type Props = ComponentProps<'div'> & { size?: 'base' | 'sm' | 'lg' };

const SIZES = { sm: 'rounded-xl p-4', base: 'rounded-xl p-6', lg: 'rounded-2xl p-6' };

export default function Card({ size = 'base', className, ...props }: Props) {
    return (
        <div
            className={cx(
                'border border-zinc-800/10 bg-white shadow-xs dark:border-white/10 dark:bg-white/10',
                SIZES[size],
                className,
            )}
            {...props}
        />
    );
}
