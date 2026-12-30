import { ExclamationTriangleIcon } from '@heroicons/react/16/solid';
import { useFormContext, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

/**
 * What the server said about the field of this name. Inside an Inertia `<Form>`, those are that form's errors, and
 * elsewhere the page's.
 */
export function useError(name: string | undefined, given: string | undefined): string | undefined {
    const form = useFormContext();
    const { errors } = usePage().props;

    if (given !== undefined || !name) {
        return given;
    }

    return (form ? form.errors : errors)[name] as string | undefined;
}

export const LABEL = 'text-sm font-medium text-zinc-800 dark:text-white';
export const DESCRIPTION = 'text-sm text-zinc-500 dark:text-white/60';

/** The frame that text fields and lists to choose from share. */
export const CONTROL =
    'h-10 w-full rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white px-3 text-base text-zinc-700 shadow-xs placeholder:text-zinc-400 disabled:text-zinc-500 aria-invalid:border-red-500 data-invalid:border-red-500 sm:text-sm dark:border-white/10 dark:bg-white/10 dark:text-zinc-300 dark:placeholder:text-zinc-400';

export function ErrorText({ children }: { children: ReactNode }) {
    return (
        <span role="alert" className="text-sm font-medium text-red-500 dark:text-red-400">
            <ExclamationTriangleIcon aria-hidden="true" className="mr-1 inline size-4 align-[-3px]" />
            {children}
        </span>
    );
}
