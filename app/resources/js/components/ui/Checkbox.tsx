import { Checkbox as BaseCheckbox } from '@base-ui/react/checkbox';
import { CheckIcon } from '@heroicons/react/16/solid';
import { type ComponentProps, type ReactNode, useId } from 'react';

import { cx } from './cx';
import { DESCRIPTION, ErrorText, LABEL, useError, useFormReset } from './field';

type Props = Omit<ComponentProps<typeof BaseCheckbox.Root>, 'className'> & {
    label: ReactNode;
    description?: ReactNode;
    error?: string;
    className?: string;
};

export default function Checkbox({ label, description, error, className, ...props }: Props) {
    const id = useId();
    const message = useError(props.name, error);
    const describedBy = [description && `${id}-description`, message && id].filter(Boolean).join(' ') || undefined;
    const [ref, round] = useFormReset();
    // Always inside the same element, so that the box keeps its state and the focus when a refusal comes.
    return (
        <div ref={ref} className={cx('flex flex-col gap-2', className)}>
            <div className="flex items-start gap-3">
                <BaseCheckbox.Root
                    key={round}
                    id={`${id}-box`}
                    className="mt-px flex size-[1.125rem] shrink-0 cursor-pointer items-center data-disabled:cursor-default data-disabled:opacity-50 justify-center rounded-[0.3rem] border border-zinc-300 bg-white shadow-xs data-checked:border-transparent data-checked:bg-accent dark:border-white/10 dark:bg-white/10 dark:data-checked:bg-accent"
                    aria-labelledby={`${id}-label`}
                    aria-invalid={message ? true : undefined}
                    aria-describedby={describedBy}
                    {...props}
                >
                    <BaseCheckbox.Indicator>
                        <CheckIcon className="size-3.5 text-accent-foreground" />
                    </BaseCheckbox.Indicator>
                </BaseCheckbox.Root>
                <div className="flex min-w-0 flex-col gap-2 wrap-anywhere">
                    <label
                        id={`${id}-label`}
                        htmlFor={`${id}-box`}
                        className={cx(LABEL, props.disabled ? 'opacity-50' : 'cursor-pointer')}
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
            {message && (
                <p id={id}>
                    <ErrorText>{message}</ErrorText>
                </p>
            )}
        </div>
    );
}
