import { Switch as BaseSwitch } from '@base-ui/react/switch';
import { type ComponentProps, type ReactNode, useId } from 'react';

import { cx } from './cx';
import { DESCRIPTION, ErrorText, LABEL, useFormReset } from './field';

type Props = Omit<ComponentProps<typeof BaseSwitch.Root>, 'className'> & {
    label: ReactNode;
    description?: ReactNode;
    error?: string;
    /** `start` puts the switch before its label, `end` at the far side of the line. */
    align?: 'start' | 'end';
    className?: string;
};

export default function Switch({ label, description, error, align = 'end', className, ...props }: Props) {
    const id = useId();
    const [ref, round] = useFormReset();

    return (
        <div ref={ref} className={cx('flex items-start gap-3', className)}>
            <BaseSwitch.Root
                key={round}
                id={id}
                aria-labelledby={props['aria-label'] ? undefined : `${id}-label`}
                aria-describedby={
                    [description && `${id}-description`, error && `${id}-error`].filter(Boolean).join(' ') || undefined
                }
                aria-invalid={error ? true : undefined}
                className={cx(
                    'relative h-5 w-8 shrink-0 cursor-pointer rounded-full bg-zinc-800/15 transition-colors data-checked:bg-accent data-disabled:cursor-default data-disabled:opacity-50 dark:bg-white/20 dark:data-checked:bg-accent',
                    align === 'end' && 'order-last ml-auto',
                )}
                {...props}
            >
                <BaseSwitch.Thumb className="block size-3.5 translate-x-[0.1875rem] translate-y-[0.1875rem] rounded-full bg-white transition-transform data-checked:translate-x-[0.9375rem] data-checked:bg-accent-foreground" />
            </BaseSwitch.Root>
            <div className="flex flex-col gap-3">
                <label id={`${id}-label`} htmlFor={id} className={cx(LABEL, 'cursor-pointer')}>
                    {label}
                </label>
                {description && (
                    <p id={`${id}-description`} className={cx(DESCRIPTION, '-mt-1')}>
                        {description}
                    </p>
                )}
                {error && (
                    <p id={`${id}-error`}>
                        <ErrorText>{error}</ErrorText>
                    </p>
                )}
            </div>
        </div>
    );
}
