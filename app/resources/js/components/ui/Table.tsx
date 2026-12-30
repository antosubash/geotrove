import type { ComponentProps } from 'react';

import { cx } from './cx';

type Align = { align?: 'start' | 'end' };

const LINE = 'border-zinc-800/10 dark:border-white/20';

/** The box around it scrolls sideways when the table is wider than the page. */
function Table({ containerClassName, className, ...props }: ComponentProps<'table'> & { containerClassName?: string }) {
    return (
        <div className={cx('overflow-x-auto', containerClassName)}>
            <table className={cx('min-w-full whitespace-nowrap', className)} {...props} />
        </div>
    );
}

function Columns({ children }: { children: React.ReactNode }) {
    return (
        <thead className={cx('border-b', LINE)}>
            <tr>{children}</tr>
        </thead>
    );
}

function Column({ align = 'start', className, ...props }: Omit<ComponentProps<'th'>, 'align'> & Align) {
    return (
        <th
            scope="col"
            className={cx(
                'p-3 text-sm font-medium text-zinc-800 first:pl-0 last:pr-0 dark:text-white',
                align === 'end' ? 'text-end' : 'text-start',
                className,
            )}
            {...props}
        />
    );
}

function Rows(props: ComponentProps<'tbody'>) {
    return <tbody className="divide-y divide-zinc-800/10 dark:divide-white/20" {...props} />;
}

function Row(props: ComponentProps<'tr'>) {
    return <tr {...props} />;
}

function Cell({
    align = 'start',
    variant = 'default',
    className,
    ...props
}: Omit<ComponentProps<'td'>, 'align'> & Align & { variant?: 'default' | 'strong' }) {
    return (
        <td
            className={cx(
                'p-3 text-sm first:pl-0 last:pr-0',
                variant === 'strong' ? 'font-medium text-zinc-800 dark:text-white' : 'text-zinc-500 dark:text-zinc-300',
                align === 'end' ? 'text-end' : 'text-start',
                className,
            )}
            {...props}
        />
    );
}

export default Object.assign(Table, { Columns, Column, Rows, Row, Cell });
