import { Field } from '@base-ui/react/field';
import { Input as BaseInput } from '@base-ui/react/input';
import { EyeIcon, EyeSlashIcon } from '@heroicons/react/20/solid';
import { type ComponentProps, type ComponentType, type ReactNode, useState } from 'react';

import { t } from '@/lib/i18n';

import { cx } from './cx';
import { CONTROL, DESCRIPTION, ErrorText, LABEL, useError } from './field';

type Props = ComponentProps<typeof BaseInput> & {
    label?: ReactNode;
    description?: ReactNode;
    error?: string;
    variant?: 'outline' | 'filled';
    /** Adds a button that shows and hides a password. */
    viewable?: boolean;
    /** Drawn inside the field, before what is typed. */
    icon?: ComponentType<{ className?: string }>;
    className?: string;
};

/** The browser's own button and name of the file, in the looks of this app. */
const FILE =
    'block w-full text-sm text-zinc-500 file:mr-3 file:h-10 file:cursor-pointer file:rounded-lg file:border file:border-zinc-200 file:bg-white file:px-4 file:font-medium file:text-zinc-800 dark:text-zinc-300 dark:file:border-zinc-600 dark:file:bg-zinc-700 dark:file:text-white';

export default function Input({
    label,
    description,
    error,
    variant = 'outline',
    viewable,
    icon: Icon,
    className,
    type,
    ...props
}: Props) {
    const message = useError(props.name, error);
    const [shown, setShown] = useState(false);
    const Eye = shown ? EyeSlashIcon : EyeIcon;

    return (
        <Field.Root invalid={Boolean(message)} className={cx('flex w-full min-w-0 flex-col gap-3', className)}>
            {label && <Field.Label className={LABEL}>{label}</Field.Label>}
            {description && <Field.Description className={cx(DESCRIPTION, '-mt-1')}>{description}</Field.Description>}
            <div className="relative">
                {Icon && (
                    <Icon
                        aria-hidden="true"
                        className="pointer-events-none absolute top-2.5 left-3 size-5 text-zinc-400"
                    />
                )}
                <BaseInput
                    type={viewable && shown ? 'text' : type}
                    className={cx(
                        type === 'file' ? FILE : CONTROL,
                        Icon && 'pl-10',
                        variant === 'filled' && 'border-0 bg-zinc-800/5 shadow-none dark:bg-white/10',
                        viewable && 'pr-10',
                    )}
                    {...props}
                />
                {viewable && (
                    <button
                        type="button"
                        aria-label={t('Toggle password visibility')}
                        aria-pressed={shown}
                        onClick={() => setShown(!shown)}
                        className="absolute inset-y-0 right-0 flex w-10 cursor-pointer items-center justify-center text-zinc-500 hover:text-zinc-800 dark:text-white/70 dark:hover:text-white"
                    >
                        <Eye aria-hidden="true" className="size-5" />
                    </button>
                )}
            </div>
            {message && (
                <Field.Error match>
                    <ErrorText>{message}</ErrorText>
                </Field.Error>
            )}
        </Field.Root>
    );
}
