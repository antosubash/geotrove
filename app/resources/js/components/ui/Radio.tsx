import { Radio as BaseRadio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { type ComponentProps, type ReactNode, useId } from 'react';

import { cx } from './cx';
import { DESCRIPTION, ErrorText, LABEL, useError } from './field';

type Props = {
    value: string;
    label: ReactNode;
    description?: ReactNode;
};

function Radio({ value, label, description }: Props) {
    const id = useId();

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
    onValueChange?: (value: string) => void;
    className?: string;
};

function Group({ label, error, onValueChange, className, children, ...props }: GroupProps) {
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
                className="flex flex-col gap-3"
                {...props}
            >
                {children}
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
