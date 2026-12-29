/** A draft on the page of its author, saved as they work on it. */

import { router } from '@inertiajs/react';
import { useEffect, useState, useSyncExternalStore } from 'react';

import { csrfToken } from '@/lib/csrf';
import { t } from '@/lib/i18n';
import { createSaver, type Answer, type Draft } from '@/lib/map-draft';
import { type Review, withoutWaiting } from '@/lib/reviews';
import { useAskBeforeLeaving } from '@/lib/use-ask-before-leaving';

async function send(id: string, content: Draft, revision: number): Promise<Answer> {
    const response = await fetch(`/presentations/${id}/draft`, {
        method: 'PUT',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-XSRF-TOKEN': csrfToken(),
        },
        body: JSON.stringify({ revision, content }),
    });
    if (response.ok) {
        const stored = (await response.json()) as { revision: number; content: Draft };

        return { kind: 'saved', ...stored };
    }
    if (response.status === 409) return { kind: 'changed' };
    // Trying again would not help: the next change does, once the author has signed in again.
    if ([401, 403, 404, 419].includes(response.status)) {
        const lost = t(
            'Your changes cannot be saved. You may be signed out, or the draft is gone. Sign in again in another tab, then change something here.',
        );

        return { kind: 'refused', errors: { draft: lost } };
    }
    if (response.status === 422) {
        const { errors } = (await response.json()) as { errors: Record<string, string[]> };

        return {
            kind: 'refused',
            errors: Object.fromEntries(Object.entries(errors).map(([field, all]) => [field, all[0]!])),
        };
    }
    // A gateway gave up, and the server may still store it.
    if ([502, 503, 504].includes(response.status)) throw new Error(`No answer to saving: ${response.status}`);

    return { kind: 'failed' };
}

/** The content as it is now, how far it is saved, and how to change it. It starts from the props of the first time. */
export function useDraft(id: string, revision: number, content: Draft) {
    const [saver] = useState(() =>
        createSaver({
            content,
            revision,
            send: (content, revision) => send(id, content, revision),
            // Keeps what Back shows later as it is stored, with the revision that the next change needs.
            onSaved: (content, revision) =>
                router.replace({
                    preserveScroll: true,
                    preserveState: true,
                    props: (current) => ({
                        ...current,
                        content,
                        presentation: { ...(current.presentation as object), revision },
                        // The server ended a review that waited, because it was about the draft before.
                        review: withoutWaiting(current.review as Review | null),
                    }),
                }),
        }),
    );
    const saving = useSyncExternalStore(saver.subscribe, saver.get, saver.get);
    const stopAsking = useAskBeforeLeaving(
        saving.state !== 'saved',
        t('Your last changes are not saved yet. Leave the page anyway?'),
    );
    useEffect(() => {
        saver.start();
        window.addEventListener('online', saver.flush);

        return () => {
            saver.stop();
            window.removeEventListener('online', saver.flush);
        };
    }, [saver]);

    return { ...saving, change: saver.change, key: saver.key, stopAsking };
}
