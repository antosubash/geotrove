import { useRender } from '@base-ui/react/use-render';
import type { ReactElement } from 'react';

import Anchor, { type AnchorProps } from './anchor';
import { cx } from './cx';

type Props = Omit<AnchorProps, 'href'> & {
    href?: string;
    variant?: 'default' | 'subtle';
    /** Draws the link as this element instead, such as a plain `<a>` to another website. */
    render?: ReactElement<Record<string, unknown>>;
};

export default function Link({ href, variant = 'default', className, render, ...props }: Props) {
    const styles = cx(
        'cursor-pointer font-medium',
        variant === 'subtle'
            ? 'text-zinc-500 hover:text-zinc-800 dark:text-white/70 dark:hover:text-white'
            : 'text-accent-content underline decoration-zinc-800/20 underline-offset-[6px] hover:decoration-current dark:decoration-white/20',
        className,
    );

    return useRender({
        render: render ?? <Anchor href={href ?? ''} />,
        props: { ...props, ...(href !== undefined && { href }), className: styles },
    });
}
