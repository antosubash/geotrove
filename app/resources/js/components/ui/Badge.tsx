import type { ComponentProps } from 'react';

import { cx } from './cx';

type Props = ComponentProps<'span'> & { size?: 'base' | 'sm' };

export default function Badge({ size = 'base', className, ...props }: Props) {
    return (
        <span
            className={cx(
                'inline-flex items-center rounded-md bg-zinc-400/15 px-2 font-medium whitespace-nowrap text-zinc-700 dark:bg-zinc-400/40 dark:text-zinc-200',
                size === 'sm' ? 'py-1 text-xs leading-4' : 'py-1 text-sm',
                className,
            )}
            {...props}
        />
    );
}
