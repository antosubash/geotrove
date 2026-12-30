import { Radio as BaseRadio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { type ComponentProps, createContext, type ReactNode, useContext, useId } from 'react';

import { cx } from './cx';
import { DESCRIPTION, ErrorText, LABEL, useError } from './field';

type Props = {
    value: string;
    label: ReactNode;
    description?: ReactNode;
};

/** `segmented` draws the choices beside each other as one control. */
const Segmented = createContext(false);

function Radio({ value, label, description }: Props) {
    const id = useId();
    const segmented = useContext(Segmented);

    if (segmented) {
        return (
            <BaseRadio.Root
                value={value}
                className="flex h-8 flex-1 cursor-pointer items-center justify-center rounded-md px-4 text-sm font-medium text-zinc-600 hover:text-zinc-800 dark:hover:text-white data-checked:bg-white data-checked:text-zinc-800 data-checked:shadow-xs dark:text-white/70 dark:data-checked:bg-white/20 dark:data-checked:text-white"
            >
                {label}
            </BaseRadio.Root>
        );
    }

    return (
        <div className="flex gap-3">
            <BaseRadio.Root
                value={value}
                aria-labelledby={`${id}-label`}
                aria-describedby={description ? `${id}-description` : undefined}
                id={id}
                className="mt-px flex size-[1.125rem] shrink-0 cursor-pointer items-center justify-center rounded-full border border-zinc-300 bg-white shadow-xs data-checked:border-transparent data-checked:bg-accent dark:border-white/10 dark:bg-white/10 dark:data-checked:bg-accent"
            >
                <BaseRadio.Indicator className="size-2 rounded-full bg-accent-foreground" />
            </BaseRadio.Root>
            <div className="flex flex-col gap-2">
                <label id={`${id}-label`} htmlFor={id} className={cx(LABEL, 'cursor-pointer')}>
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
    error?: string;
    variant?: 'default' | 'segmented';
    onValueChange?: (value: string) => void;
    className?: string;
};

function Group({ label, error, variant = 'default', onValueChange, className, children, ...props }: GroupProps) {
    const id = useId();
    const message = useError(props.name, error);

    return (
        <div className={cx('flex flex-col gap-3', className)}>
            {label && (
                <div id={id} className={LABEL}>
                    {label}
                </div>
            )}
            <RadioGroup
                aria-labelledby={label ? id : undefined}
                aria-describedby={message ? `${id}-error` : undefined}
                onValueChange={(value) => onValueChange?.(String(value))}
                className={
                    variant === 'segmented'
                        ? 'flex rounded-lg bg-zinc-800/5 p-1 dark:bg-white/10'
                        : 'flex flex-col gap-3'
                }
                {...props}
            >
                <Segmented.Provider value={variant === 'segmented'}>{children}</Segmented.Provider>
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
