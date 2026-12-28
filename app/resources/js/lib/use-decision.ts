import { router } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';

/** Sends what someone decides about a report. `run` names the copy of the photo that they have looked at. */
export function useDecision<Decision extends string>(address: string, run: string | null, onDecided: () => void) {
    const [deciding, setDeciding] = useState<Decision>();
    const [problem, setProblem] = useState('');

    /** Rejects with what to tell the person. */
    const decide = (decision: Decision) =>
        new Promise<void>((resolve, reject) => {
            setDeciding(decision);
            setProblem('');
            router.post(
                address,
                { decision, run },
                {
                    preserveScroll: true,
                    preserveState: true,
                    onSuccess: () => {
                        onDecided();
                        resolve();
                    },
                    onError: (errors) => reject(new Error(Object.values(errors)[0])),
                    onHttpException: (response) => {
                        reject(
                            new Error(
                                response.status === 409 || response.status === 404
                                    ? t(
                                          'Someone else has decided about this report or covered the photo again. Reload the page.',
                                      )
                                    : t('The server could not store it. Try again in a moment.'),
                            ),
                        );
                        return false;
                    },
                    onNetworkError: () => {
                        reject(new Error(t('The connection was lost.')));
                        return false;
                    },
                    onFinish: () => setDeciding(undefined),
                },
            );
        });

    /** What the button for a decision needs. */
    const button = (decision: Decision) => ({
        loading: deciding === decision,
        disabled: deciding !== undefined,
        className: 'grow sm:grow-0',
        onClick: (event: React.MouseEvent) => {
            // The second click of a double click would fall on the report that moves up.
            if (event.detail < 2) decide(decision).catch((error: Error) => setProblem(error.message));
        },
    });

    return { decide, button, problem };
}
