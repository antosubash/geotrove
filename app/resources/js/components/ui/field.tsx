import { ExclamationTriangleIcon } from '@heroicons/react/16/solid';
import { Field } from '@base-ui/react/field';
import { useFormContext, usePage } from '@inertiajs/react';
import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react';

import { cx } from './cx';

/**
 * What the server said about the field of this name. Inside an Inertia `<Form>`, those are that form's errors, and
 * elsewhere the page's.
 */
export function useError(name: string | undefined, given: string | undefined): string | undefined {
    const form = useFormContext();
    const errors = usePageErrors();

    if (given !== undefined || !name) {
        return given;
    }

    return (form ? form.errors : errors)?.[name] as string | undefined;
}

/** Nothing outside Inertia, such as on a map on another website, where asking for the page fails. */
function usePageErrors() {
    try {
        return usePage().props.errors;
    } catch {
        return undefined;
    }
}

/**
 * A form that is emptied after it was sent puts the boxes of the browser back, but not what these controls show, which
 * would then differ from what is sent next. The number changes then, and as a `key` draws the control afresh.
 */
export function useFormReset(onReset?: () => void) {
    const [round, setRound] = useState(0);
    const latest = useRef(onReset);
    useEffect(() => {
        latest.current = onReset;
    });
    const ref = useCallback((node: HTMLElement | null) => {
        const form = node?.closest('form');
        const reset = () => {
            setRound((before) => before + 1);
            latest.current?.();
        };
        form?.addEventListener('reset', reset);
        return () => form?.removeEventListener('reset', reset);
    }, []);

    return [ref, round] as const;
}

export const LABEL = 'text-sm font-medium text-zinc-800 dark:text-white';
export const DESCRIPTION = 'text-sm text-zinc-500 dark:text-white/60';

/** The frame that text fields and lists to choose from share. */
export const CONTROL =
    'h-10 w-full rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white px-3 text-base text-zinc-700 shadow-xs placeholder:text-zinc-400 disabled:text-zinc-500 aria-invalid:border-red-500 data-invalid:border-red-500 sm:text-sm dark:border-white/10 dark:bg-white/10 dark:text-zinc-300 dark:placeholder:text-zinc-400';

export function ErrorText({ children }: { children: ReactNode }) {
    return (
        <span role="alert" className="text-sm font-medium text-red-500 dark:text-red-300">
            <ExclamationTriangleIcon aria-hidden="true" className="mr-1 inline size-4 align-[-3px]" />
            {children}
        </span>
    );
}

/** A word beside a label, such as that the field may stay empty. It is part of the label, so it is read with it. */
export function LabelBadge({ children }: { children: ReactNode }) {
    return (
        <span className="ml-2 rounded-md bg-zinc-800/5 px-1.5 py-0.5 text-xs font-medium text-zinc-600 dark:bg-white/10 dark:text-white/70">
            {children}
        </span>
    );
}

/** The label, the words below it and the refusal that stand around a field. */
export function Framed({
    label,
    badge,
    description,
    message,
    className,
    children,
}: {
    label?: ReactNode;
    badge?: ReactNode;
    description?: ReactNode;
    message?: string;
    className?: string;
    children: ReactNode;
}) {
    return (
        <Field.Root invalid={Boolean(message)} className={cx('flex w-full min-w-0 flex-col gap-3', className)}>
            {label && (
                <Field.Label className={LABEL}>
                    {label}
                    {badge && <LabelBadge>{badge}</LabelBadge>}
                </Field.Label>
            )}
            {description && <Field.Description className={cx(DESCRIPTION, '-mt-1')}>{description}</Field.Description>}
            {children}
            {message && (
                <Field.Error match>
                    <ErrorText>{message}</ErrorText>
                </Field.Error>
            )}
        </Field.Root>
    );
}
