import { router } from '@inertiajs/react';
import { useCallback, useRef } from 'react';

type Options = NonNullable<Parameters<typeof router.reload>[0]>;

/**
 * Asks for parts of the page again, and drops the request before it that has no answer yet. Inertia runs such requests
 * side by side, so an older answer could otherwise come last and win.
 */
export function useLatestReload(): (options: Options) => void {
    const cancel = useRef<() => void>(undefined);

    return useCallback((options: Options) => {
        cancel.current?.();
        router.reload({ ...options, onCancelToken: (token) => (cancel.current = () => token.cancel()) });
    }, []);
}
