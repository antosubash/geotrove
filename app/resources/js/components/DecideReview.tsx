import { Button, Callout, Checkbox, Textarea } from '@fluxui-dev/react';
import { router, useForm } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';

interface Props {
    id: string;
    /** Stands for the state of the dataset that the page shows. */
    seen: string;
    onDecided: () => void;
}

/** Lets a reviewer approve or refuse what the owner has sent. */
export default function DecideReview({ id, seen, onDecided }: Props) {
    const form = useForm({ answer: '', looked: false });
    const { data, processing } = form;
    // Of a field that is no part of this form.
    const errors: Partial<Record<string, string>> = form.errors;
    const [problem, setProblem] = useState('');

    function decide(approved: boolean, event: React.MouseEvent) {
        // The second click of a double click would fall on the review that moves up.
        if (event.detail > 1) return;
        setProblem('');
        form.transform(({ answer }) => ({ approved, answer, seen }));
        form.post(`/reviews/${id}/decision`, {
            preserveScroll: true,
            preserveState: true,
            onSuccess: onDecided,
            // The page shows the dataset as it is now, so it has to be looked at again.
            onError: () => form.setData('looked', false),
            onHttpException: (response) => {
                if (response.status === 404) router.reload();
                setProblem(
                    response.status === 404
                        ? t('This did not wait for a review any more. Nothing has changed.')
                        : t('The server could not store it. Try again in a moment.'),
                );
                return false;
            },
            onNetworkError: () => {
                setProblem(t('The connection was lost.'));
                return false;
            },
        });
    }

    return (
        <div className="flex flex-col gap-4">
            <Textarea
                label={t('Answer')}
                description={t('The owner gets to read it. If you refuse, say why.')}
                rows={2}
                maxLength={1000}
                value={data.answer}
                onChange={(event) => form.setData('answer', event.target.value)}
                error={errors.answer}
            />
            <Checkbox
                label={t('I have looked at everything that everyone would get')}
                checked={data.looked}
                onCheckedChange={(looked) => form.setData('looked', looked)}
            />
            {(problem || errors.seen) && (
                <div role="alert">
                    <Callout variant="danger" heading={problem || errors.seen} />
                </div>
            )}
            <div className="flex flex-wrap gap-2">
                <Button
                    variant="primary"
                    className="grow sm:grow-0"
                    disabled={processing || !data.looked}
                    onClick={(event) => decide(true, event)}
                >
                    {t('Approve')}
                </Button>
                <Button className="grow sm:grow-0" disabled={processing} onClick={(event) => decide(false, event)}>
                    {t('Refuse')}
                </Button>
            </div>
        </div>
    );
}
