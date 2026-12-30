import {
    CheckCircleIcon,
    ExclamationCircleIcon,
    ExclamationTriangleIcon,
    InformationCircleIcon,
} from '@heroicons/react/16/solid';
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
        icon: InformationCircleIcon,
        box: 'border-zinc-200 bg-zinc-50 dark:border-white/10 dark:bg-white/10',
        head: 'text-zinc-800 dark:text-white',
    },
    success: {
        icon: CheckCircleIcon,
        box: 'border-green-200 bg-green-50 dark:border-green-400/25 dark:bg-green-400/15',
        head: 'text-green-600 dark:text-green-200',
    },
    warning: {
        icon: ExclamationTriangleIcon,
        box: 'border-yellow-200 bg-yellow-50 dark:border-yellow-400/25 dark:bg-yellow-400/15',
        head: 'text-yellow-600 dark:text-yellow-200',
    },
    danger: {
        icon: ExclamationCircleIcon,
        box: 'border-red-200 bg-red-50 dark:border-red-400/25 dark:bg-red-400/15',
        head: 'text-red-700 dark:text-red-200',
    },
};

export default function Callout({ variant = 'default', heading, text, actions, className, children, ...props }: Props) {
    const { icon: Icon, box, head } = VARIANTS[variant];

    return (
        <div className={cx('flex gap-2 rounded-xl border p-4', box, className)} {...props}>
            <Icon aria-hidden="true" className={cx('mt-0.5 size-4 shrink-0', head)} />
            <div className="min-w-0 grow">
                {heading && <div className={cx('text-sm font-medium', head)}>{heading}</div>}
                {/* Darker than plain text elsewhere, which is too faint on a tinted ground. */}
                {text && <p className="mt-1 text-sm text-zinc-600 dark:text-white/70">{text}</p>}
                {children && (
                    // The same darker words as `text`, unless they are marked as strong.
                    <div className="mt-2 flex flex-col gap-2 [&_[data-variant=default]]:text-zinc-600 dark:[&_[data-variant=default]]:text-white/70">
                        {children}
                    </div>
                )}
                {actions && <div className="mt-3 flex flex-wrap gap-2">{actions}</div>}
            </div>
        </div>
    );
}
