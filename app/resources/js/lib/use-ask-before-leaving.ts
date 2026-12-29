import { router } from '@inertiajs/react';
import { useCallback, useEffect, useRef } from 'react';

import { beforeBack } from '@/lib/back-button';
import { leavesPage } from '@/lib/leaves-page';

/**
 * While `active`, asks before the page is left, which would lose something. The returned function stops the asking
 * at once, for a page that is about to start itself anew.
 */
export function useAskBeforeLeaving(active: boolean, question: string): () => void {
    const stopped = useRef(false);

    useEffect(() => {
        if (!active) return;
        stopped.current = false;
        const leave = () => stopped.current || window.confirm(question);
        // The browser words this question itself, for closing and reloading.
        const unload = (event: BeforeUnloadEvent) => {
            if (!stopped.current) event.preventDefault();
        };
        window.addEventListener('beforeunload', unload);
        // Links inside the app do not unload anything, so they are asked about here.
        const stopAsking = router.on('before', (event) => {
            if (leavesPage(event.detail.visit, window.location.href) && !leave()) event.preventDefault();
        });
        // Back and Forward start no visit, so they are caught before Inertia hears of them.
        const here = { state: window.history.state as unknown, url: window.location.href };
        const stopGuarding = beforeBack(() => {
            if (window.location.href === here.url || leave()) return true;
            window.history.pushState(here.state, '', here.url);
            return false;
        });
        return () => {
            window.removeEventListener('beforeunload', unload);
            stopGuarding();
            stopAsking();
        };
    }, [active, question]);

    return useCallback(() => {
        stopped.current = true;
    }, []);
}
