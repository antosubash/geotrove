import { Field } from '@base-ui/react/field';
import { ChevronUpDownIcon } from '@heroicons/react/16/solid';
import type { ComponentProps, ReactNode } from 'react';

import { cx } from './cx';
import { CONTROL, Framed, useError } from './field';

type Props = Omit<ComponentProps<'select'>, 'size'> & {
    label?: ReactNode;
    description?: ReactNode;
    error?: string;
    /** Shown while the value is empty. */
    placeholder?: string;
    onValueChange?: (value: string) => void;
};

/** The browser's own list: phones show their own picker for it. */
function Select({
    label,
    description,
    error,
    placeholder,
    onValueChange,
    onChange,
    className,
    children,
    ...props
}: Props) {
    const message = useError(props.name, error);

    return (
        <Framed label={label} description={description} message={message} className={className}>
            <div className="relative">
                <Field.Control
                    render={
                        <select
                            {...props}
                            // Or the browser would take the first choice, as the offer to choose cannot be chosen.
                            defaultValue={
                                placeholder && props.value === undefined
                                    ? (props.defaultValue ?? '')
                                    : props.defaultValue
                            }
                            className={cx(CONTROL, 'cursor-pointer appearance-none pr-10 dark:*:bg-zinc-700')}
                        >
                            {placeholder && (
                                <option value="" disabled hidden>
                                    {placeholder}
                                </option>
                            )}
                            {children}
                        </select>
                    }
                    onChange={(event) => {
                        onChange?.(event as unknown as React.ChangeEvent<HTMLSelectElement>);
                        onValueChange?.((event.target as unknown as HTMLSelectElement).value);
                    }}
                />
                <ChevronUpDownIcon
                    aria-hidden="true"
                    className="pointer-events-none absolute top-3 right-3 size-4 text-zinc-400"
                />
            </div>
        </Framed>
    );
}

export default Object.assign(Select, { Option: (props: ComponentProps<'option'>) => <option {...props} /> });
