import type { ComponentProps } from 'react';

import { cx } from './cx';

type Props = Omit<ComponentProps<'span'>, 'color'> & { size?: 'base' | 'sm'; color?: keyof typeof COLORS };

const COLORS = {
    zinc: 'bg-zinc-400/15 text-zinc-700 dark:bg-zinc-400/40 dark:text-zinc-200',
    emerald: 'bg-emerald-400/20 text-emerald-800 dark:bg-emerald-400/40 dark:text-emerald-200',
    sky: 'bg-sky-400/20 text-sky-800 dark:bg-sky-400/40 dark:text-sky-200',
    blue: 'bg-blue-400/20 text-blue-800 dark:bg-blue-400/40 dark:text-blue-200',
    amber: 'bg-amber-400/25 text-amber-800 dark:bg-amber-400/40 dark:text-amber-100',
    red: 'bg-red-400/20 text-red-700 dark:bg-red-400/40 dark:text-red-200',
};

export default function Badge({ size = 'base', color = 'zinc', className, ...props }: Props) {
    return (
        <span
            className={cx(
                'inline-flex items-center rounded-md px-2 font-medium whitespace-nowrap',
                COLORS[color],
                size === 'sm' ? 'py-1 text-xs leading-4' : 'py-1 text-sm',
                className,
            )}
            {...props}
        />
    );
}
