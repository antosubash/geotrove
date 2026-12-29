import { Button, Callout, Input, Textarea } from '@fluxui-dev/react';
import { useForm } from '@inertiajs/react';
import { useState } from 'react';

import { endOfDay, today } from '@/lib/end-of-day';
import { t } from '@/lib/i18n';

type Decision = 'granted' | 'refused';

interface Props {
    id: string;
    name: string;
    /** The request leaves the list then, also if someone has answered it before. */
    onDecided: () => void;
}

/** Lets the owner of a dataset grant or refuse a request. */
export default function AnswerRequest({ id, name, onDecided }: Props) {
    const form = useForm({ expires_at: '', answer: '' });
    const { data, errors, processing } = form;
    const [problem, setProblem] = useState('');

    function decide(decision: Decision, event: React.MouseEvent) {
        // The second click of a double click would fall on the request that moves up.
        if (event.detail > 1) return;
        setProblem('');
        form.transform(({ expires_at, answer }) => ({
            decision,
            answer,
            expires_at: decision === 'granted' ? endOfDay(expires_at) : '',
        }));
        form.post(`/access-requests/${id}/decision`, {
            preserveScroll: true,
            preserveState: true,
            onSuccess: onDecided,
            onError: (errors) => {
                // The request does not wait any more. It has left the list, and the page says why.
                if ('decision' in errors) onDecided();
            },
            onHttpException: (response) => {
                setProblem(
                    response.status === 404
                        ? t('This request did not wait any more. Nothing has changed.')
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
                badge={t('Optional')}
                description={t(':name gets to read it.', { name })}
                rows={2}
                maxLength={1000}
                value={data.answer}
                onChange={(event) => form.setData('answer', event.target.value)}
                error={errors.answer}
            />
            <Input
                type="date"
                label={t('Last day of access')}
                badge={t('Optional')}
                description={t('Leave empty to grant it without an end date.')}
                min={today()}
                value={data.expires_at}
                onChange={(event) => form.setData('expires_at', event.target.value)}
                error={errors.expires_at}
            />
            {problem && (
                <div role="alert">
                    <Callout variant="danger" heading={problem} />
                </div>
            )}
            <div className="flex flex-wrap gap-2">
                <Button
                    variant="primary"
                    className="grow sm:grow-0"
                    disabled={processing}
                    onClick={(event) => decide('granted', event)}
                >
                    {t('Grant access')}
                </Button>
                <Button className="grow sm:grow-0" disabled={processing} onClick={(event) => decide('refused', event)}>
                    {t('Refuse')}
                </Button>
            </div>
        </div>
    );
}
