import type { ComponentProps } from 'react';

import { cx } from './cx';

type Props = ComponentProps<'h2'> & {
    size?: 'base' | 'lg' | 'xl' | '2xl';
    level?: 1 | 2 | 3 | 4;
};

const SIZES = { base: 'text-sm', lg: 'text-base', xl: 'text-2xl', '2xl': 'text-4xl' };

export default function Heading({ size = 'base', level, className, ...props }: Props) {
    const Tag = level ? (`h${level}` as const) : 'div';

    return (
        <Tag
            className={cx(
                'font-medium text-zinc-800 dark:text-white',
                SIZES[size],
                level === 1 && 'font-brand font-bold',
                className,
            )}
            {...props}
        />
    );
}
