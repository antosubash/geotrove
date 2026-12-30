import { Button as BaseButton } from '@base-ui/react/button';
import { useRender } from '@base-ui/react/use-render';
import { useFormContext } from '@inertiajs/react';
import type { ComponentProps, ComponentType, ReactElement } from 'react';

import Anchor from './anchor';
import { cx } from './cx';
import Spinner from './Spinner';

type Props = Omit<ComponentProps<'button'>, 'color'> & {
    variant?: 'outline' | 'primary' | 'danger' | 'filled' | 'ghost' | 'subtle';
    size?: 'base' | 'sm' | 'xs';
    /** Makes it a link that looks like a button. */
    href?: string;
    /** For a link: keeps what the page holds, such as what is typed. */
    preserveState?: boolean;
    render?: ReactElement<Record<string, unknown>>;
    loading?: boolean;
    /** Drawn before the words. */
    icon?: ComponentType<{ className?: string }>;
    /** Drawn after the words. */
    iconTrailing?: ComponentType<{ className?: string }>;
};

const VARIANTS = {
    outline:
        'border-zinc-200 border-b-zinc-300/80 bg-white text-zinc-800 shadow-xs hover:bg-zinc-50 dark:border-zinc-600 dark:bg-zinc-700 dark:text-white dark:hover:bg-zinc-600/75',
    primary:
        'border-black/10 bg-accent text-accent-foreground shadow-[inset_0_1px_0_rgb(255_255_255/0.2)] hover:bg-accent/90 disabled:opacity-50 data-disabled:opacity-50 dark:border-0',
    danger: 'border-black/10 bg-red-500 text-white shadow-[inset_0_1px_0_rgb(255_255_255/0.2)] hover:bg-red-600',
    filled: 'border-transparent bg-zinc-800/5 text-zinc-800 hover:bg-zinc-800/10 dark:bg-white/10 dark:text-white dark:hover:bg-white/20',
    ghost: 'border-transparent text-zinc-800 hover:bg-zinc-800/5 dark:text-white dark:hover:bg-white/15',
    subtle: 'border-transparent text-zinc-500 hover:bg-zinc-800/5 hover:text-zinc-800 dark:text-white/70 dark:hover:bg-white/15 dark:hover:text-white',
};

const SIZES = {
    base: 'h-10 rounded-lg px-4 text-sm',
    sm: 'h-8 rounded-md px-3 text-sm',
    xs: 'h-6 rounded-md px-2 text-xs',
};

/** As wide as high, for a button with nothing but an icon. */
const SQUARES = { base: 'w-10 px-0', sm: 'w-8 px-0', xs: 'w-6 px-0' };

export default function Button({
    variant = 'outline',
    size = 'base',
    href,
    preserveState,
    render,
    loading,
    icon: Icon,
    iconTrailing: Trailing,
    type = 'button',
    disabled,
    className,
    children,
    ...props
}: Props) {
    const form = useFormContext();
    // A button that sends a form shows that it is being sent, and cannot send it twice.
    const busy = loading ?? (type === 'submit' && Boolean(form?.processing));
    const square = Boolean(Icon) !== Boolean(Trailing) && !children;
    const iconSize = square && size !== 'xs' ? 'size-5' : 'size-4';
    const styles = cx(
        'relative inline-flex shrink-0 cursor-pointer items-center justify-center gap-2 border font-medium whitespace-nowrap disabled:cursor-default disabled:opacity-75 data-disabled:cursor-default data-disabled:opacity-75',
        SIZES[size],
        square && SQUARES[size],
        VARIANTS[variant],
        className,
    );
    const content = (
        <>
            {Icon && <Icon aria-hidden="true" className={cx(iconSize, 'shrink-0')} />}
            {children}
            {Trailing && <Trailing aria-hidden="true" className={cx(iconSize, 'shrink-0')} />}
        </>
    );
    const link = useRender({
        render: render ?? <Anchor href={href ?? ''} />,
        props: {
            ...props,
            ...(href !== undefined && { href }),
            ...(preserveState !== undefined && { preserveState }),
            className: styles,
            children: content,
        },
        enabled: href !== undefined || render !== undefined,
    });

    if (link) {
        return link;
    }

    return (
        <BaseButton
            type={type}
            disabled={disabled || busy}
            // Stays where the keyboard is while it waits, and still cannot be pressed.
            focusableWhenDisabled={busy}
            className={styles}
            {...props}
        >
            {busy ? (
                <>
                    <span className="inline-flex items-center gap-2 opacity-0">{content}</span>
                    <Spinner className="absolute" />
                </>
            ) : (
                content
            )}
        </BaseButton>
    );
}
