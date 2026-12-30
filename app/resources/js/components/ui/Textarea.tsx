import { Field } from '@base-ui/react/field';
import type { ComponentProps, ReactNode } from 'react';

import { cx } from './cx';
import { CONTROL, DESCRIPTION, ErrorText, LABEL, useError } from './field';

type Props = ComponentProps<'textarea'> & {
    label?: ReactNode;
    description?: ReactNode;
    error?: string;
};

export default function Textarea({ label, description, error, className, rows = 4, ...props }: Props) {
    const message = useError(props.name, error);

    return (
        <Field.Root invalid={Boolean(message)} className={cx('flex w-full min-w-0 flex-col gap-3', className)}>
            {label && <Field.Label className={LABEL}>{label}</Field.Label>}
            {description && <Field.Description className={cx(DESCRIPTION, '-mt-1')}>{description}</Field.Description>}
            <Field.Control
                render={<textarea rows={rows} {...props} />}
                className={cx(CONTROL, 'block h-auto resize-y py-2')}
            />
            {message && (
                <Field.Error match>
                    <ErrorText>{message}</ErrorText>
                </Field.Error>
            )}
        </Field.Root>
    );
}
