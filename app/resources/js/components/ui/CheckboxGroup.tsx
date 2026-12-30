import { CheckboxGroup as BaseCheckboxGroup } from '@base-ui/react/checkbox-group';
import { type ComponentProps, type ReactNode, useId } from 'react';

import { cx } from './cx';
import { LABEL } from './field';

type Props = Omit<ComponentProps<typeof BaseCheckboxGroup>, 'className'> & {
    label: ReactNode;
    className?: string;
};

/** Boxes whose ticks are one list of their values, held together by one name for them all. */
export default function CheckboxGroup({ label, className, children, ...props }: Props) {
    const id = useId();

    return (
        <div className={cx('flex flex-col gap-3', className)}>
            <div id={id} className={LABEL}>
                {label}
            </div>
            <BaseCheckboxGroup aria-labelledby={id} className="flex flex-col gap-3" {...props}>
                {children}
            </BaseCheckboxGroup>
        </div>
    );
}
