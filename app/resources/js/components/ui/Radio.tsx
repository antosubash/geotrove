import { Radio as BaseRadio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { type ComponentProps, createContext, type ReactNode, useContext, useId } from 'react';

import { cx } from './cx';
import { DESCRIPTION, ErrorText, LABEL, useError, useFormReset } from './field';

type Props = {
    value: string;
    label: ReactNode;
    description?: ReactNode;
    disabled?: boolean;
};

type Variant = 'default' | 'segmented' | 'cards';

/** `segmented` draws the choices beside each other as one control, and `cards` each as a box that is chosen. */
const Look = createContext<Variant>('default');

const CIRCLE =
    'flex size-[1.125rem] shrink-0 items-center justify-center rounded-full border border-zinc-300 bg-white shadow-xs dark:border-white/10 dark:bg-white/10';
const DOT = 'size-2 rounded-full bg-accent-foreground';

const GROUPS: Record<Variant, string> = {
    default: 'flex flex-col gap-3',
    segmented: 'flex rounded-lg bg-zinc-800/5 p-1 dark:bg-white/10',
    cards: 'flex gap-3 max-sm:flex-col',
};

function Radio({ value, label, description, disabled }: Props) {
    const id = useId();
    const look = useContext(Look);
    const labelled = {
        'aria-labelledby': `${id}-label`,
        'aria-describedby': description ? `${id}-description` : undefined,
    };

    if (look === 'cards') {
        return (
            <BaseRadio.Root
                value={value}
                disabled={disabled}
                {...labelled}
                className="group flex flex-1 cursor-pointer data-disabled:cursor-default data-disabled:opacity-50 items-start justify-between gap-3 rounded-lg border border-zinc-200 bg-white p-4 text-left data-checked:border-accent dark:border-white/10 dark:bg-white/10 dark:data-checked:border-accent"
            >
                <span className="flex flex-col gap-1">
                    <span id={`${id}-label`} className={LABEL}>
                        {label}
                    </span>
                    {description && (
                        <span id={`${id}-description`} className={cx(DESCRIPTION, 'text-xs')}>
                            {description}
                        </span>
                    )}
                </span>
                <span className={cx(CIRCLE, 'group-data-checked:border-transparent group-data-checked:bg-accent')}>
                    <BaseRadio.Indicator className={DOT} />
                </span>
            </BaseRadio.Root>
        );
    }

    if (look === 'segmented') {
        return (
            <BaseRadio.Root
                value={value}
                disabled={disabled}
                className="flex h-8 flex-1 cursor-pointer data-disabled:cursor-default data-disabled:opacity-50 items-center justify-center rounded-md px-4 text-sm font-medium text-zinc-600 not-data-disabled:hover:text-zinc-800 dark:not-data-disabled:hover:text-white data-checked:bg-white data-checked:text-zinc-800 data-checked:shadow-xs dark:text-white/70 dark:data-checked:bg-white/20 dark:data-checked:text-white"
            >
                {label}
            </BaseRadio.Root>
        );
    }

    return (
        <div className="flex gap-3">
            <BaseRadio.Root
                value={value}
                disabled={disabled}
                {...labelled}
                id={id}
                className={cx(
                    CIRCLE,
                    'mt-px cursor-pointer data-disabled:cursor-default data-disabled:opacity-50 data-checked:border-transparent data-checked:bg-accent dark:data-checked:bg-accent',
                )}
            >
                <BaseRadio.Indicator className={DOT} />
            </BaseRadio.Root>
            <div className="flex min-w-0 flex-col gap-2 wrap-anywhere">
                <label
                    id={`${id}-label`}
                    htmlFor={id}
                    className={cx(LABEL, disabled ? 'opacity-50' : 'cursor-pointer')}
                >
                    {label}
                </label>
                {description && (
                    <p id={`${id}-description`} className={DESCRIPTION}>
                        {description}
                    </p>
                )}
            </div>
        </div>
    );
}

type GroupProps = Omit<ComponentProps<typeof RadioGroup>, 'className' | 'onValueChange'> & {
    label?: ReactNode;
    description?: ReactNode;
    error?: string;
    variant?: Variant;
    onValueChange?: (value: string) => void;
    className?: string;
};

function Group({
    label,
    description,
    error,
    variant = 'default',
    onValueChange,
    className,
    children,
    ...props
}: GroupProps) {
    const id = useId();
    const message = useError(props.name, error);
    // Whoever holds the choice hears of the default, and otherwise the group starts afresh with it.
    const [ref, round] = useFormReset(() => {
        if (typeof props.defaultValue === 'string') onValueChange?.(props.defaultValue);
    });

    return (
        <div ref={ref} className={cx('flex flex-col gap-3', className)}>
            {label && (
                <div id={id} className={LABEL}>
                    {label}
                </div>
            )}
            {description && (
                <p id={`${id}-description`} className={cx(DESCRIPTION, '-mt-1')}>
                    {description}
                </p>
            )}
            <RadioGroup
                key={round}
                aria-labelledby={label ? id : undefined}
                aria-describedby={
                    [description && `${id}-description`, message && `${id}-error`].filter(Boolean).join(' ') ||
                    undefined
                }
                onValueChange={(value) => onValueChange?.(String(value))}
                className={GROUPS[variant]}
                {...props}
            >
                <Look.Provider value={variant}>{children}</Look.Provider>
            </RadioGroup>
            {message && (
                <div id={`${id}-error`}>
                    <ErrorText>{message}</ErrorText>
                </div>
            )}
        </div>
    );
}

export default Object.assign(Radio, { Group });
