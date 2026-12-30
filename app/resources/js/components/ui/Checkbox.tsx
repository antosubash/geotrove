import { Checkbox as BaseCheckbox } from '@base-ui/react/checkbox';
import { CheckIcon } from '@heroicons/react/16/solid';
import type { ComponentProps, ReactNode } from 'react';

import { cx } from './cx';
import { LABEL } from './field';

type Props = Omit<ComponentProps<typeof BaseCheckbox.Root>, 'className'> & {
    label: ReactNode;
    className?: string;
};

export default function Checkbox({ label, className, ...props }: Props) {
    return (
        <label className={cx('flex cursor-pointer items-center gap-3', className)}>
            <BaseCheckbox.Root
                className="flex size-[1.125rem] shrink-0 items-center justify-center rounded-[0.3rem] border border-zinc-300 bg-white shadow-xs data-checked:border-transparent data-checked:bg-accent dark:border-white/10 dark:bg-white/10 dark:data-checked:bg-accent"
                {...props}
            >
                <BaseCheckbox.Indicator>
                    <CheckIcon className="size-3.5 text-accent-foreground" />
                </BaseCheckbox.Indicator>
            </BaseCheckbox.Root>
            <span className={LABEL}>{label}</span>
        </label>
    );
}
