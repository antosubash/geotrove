import { Field } from '@base-ui/react/field';
import type { ComponentProps, ReactNode } from 'react';

import { cx } from './cx';
import { CONTROL, Framed, useError } from './field';

type Props = ComponentProps<'textarea'> & {
    label?: ReactNode;
    /** Stands beside the label. */
    badge?: ReactNode;
    description?: ReactNode;
    error?: string;
};

export default function Textarea({ label, badge, description, error, className, rows = 4, ...props }: Props) {
    const message = useError(props.name, error);

    return (
        <Framed label={label} badge={badge} description={description} message={message} className={className}>
            <Field.Control
                render={<textarea rows={rows} {...props} />}
                className={cx(CONTROL, 'block h-auto resize-y py-2')}
            />
        </Framed>
    );
}
