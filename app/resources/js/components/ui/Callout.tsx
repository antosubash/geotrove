import type { ComponentProps, ReactNode } from 'react';

import { cx } from './cx';

type Props = Omit<ComponentProps<'div'>, 'className' | 'children'> & {
    variant?: 'default' | 'success' | 'warning' | 'danger';
    heading?: ReactNode;
    text?: ReactNode;
    actions?: ReactNode;
    /** What stands below the heading, where words alone are not enough. */
    children?: ReactNode;
    className?: string;
};

const VARIANTS = {
    default: {
        box: 'border-zinc-200 bg-white dark:border-white/5 dark:bg-zinc-400/10',
        head: 'text-zinc-800 dark:text-zinc-200',
        words: 'text-zinc-500 dark:text-zinc-300',
    },
    success: {
        box: 'border-green-300 bg-green-50 dark:border-green-400/50 dark:bg-green-400/10',
        head: 'text-green-700 dark:text-green-200',
        words: 'text-green-700 dark:text-green-300',
    },
    warning: {
        box: 'border-yellow-400 bg-yellow-50 dark:border-yellow-400/50 dark:bg-yellow-400/10',
        head: 'text-yellow-700 dark:text-yellow-200',
        words: 'text-yellow-700 dark:text-yellow-300',
    },
    danger: {
        box: 'border-red-200 bg-red-50 dark:border-red-400/50 dark:bg-red-400/10',
        head: 'text-red-700 dark:text-red-200',
        words: 'text-red-700 dark:text-red-300',
    },
};

export default function Callout({ variant = 'default', heading, text, actions, className, children, ...props }: Props) {
    const { box, head, words } = VARIANTS[variant];

    return (
        <div className={cx('rounded-xl border py-4 ps-4 pe-5', box, className)} {...props}>
            {/* Plain text within is darker than elsewhere, where it would be too faint on a tinted ground. */}
            <div className="flex flex-col gap-2 [&_[data-variant=default]]:text-zinc-600 dark:[&_[data-variant=default]]:text-white/70">
                {heading && <div className={cx('text-sm font-medium', head)}>{heading}</div>}
                {text && <p className={cx('text-sm', words)}>{text}</p>}
                {children}
            </div>
            {actions && <div className="mt-4 flex flex-wrap gap-2">{actions}</div>}
        </div>
    );
}
