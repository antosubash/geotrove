import { Button, Callout, Checkbox, Input, Link, Text, Textarea } from '@/components/ui';
import { useForm, usePage } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import Status from '@/components/Status';
import TakeBack from '@/components/TakeBack';
import type { Asking } from '@/lib/access-requests';
import { day } from '@/lib/day';
import { rich, t } from '@/lib/i18n';

interface Props {
    datasetId: string;
    isCollection: boolean;
    asking: Asking;
    /** Whom the institute says to ask. */
    contact: string | null;
}

/** Tells someone who can only find a dataset how to get access, and lets them ask its owner. */
export default function AskForAccess({ datasetId, isCollection, asking, contact }: Props) {
    const { auth } = usePage().props;
    const isGuest = asking.state === 'guest' || asking.state === 'login';

    return (
        <Callout heading={isCollection ? t('You have to ask for these photos') : t('You have to ask for this data')}>
            <Text>
                {isCollection
                    ? t('You can read about this collection here. Its owner decides who sees the photos.')
                    : t(
                          'You can read about this dataset here. Its owner decides who gets the file and what is shown of it.',
                      )}
            </Text>
            {isGuest && auth.user && (
                <Text>
                    {rich('To ask for access, :confirm first.', {
                        confirm: <Link href="/verify-email">{t('confirm your email address')}</Link>,
                    })}
                </Text>
            )}
            {isGuest && !auth.user && (
                <Text>
                    {asking.state === 'guest'
                        ? rich('If you have an account, or if someone has shared it with you, :login first.', {
                              login: <Link href="/login">{t('log in')}</Link>,
                          })
                        : rich('To ask for access, or if someone has shared it with you, :login.', {
                              login: <Link href="/login">{t('log in')}</Link>,
                          })}
                </Text>
            )}
            {asking.state === 'guest' && !auth.user && <Question datasetId={datasetId} terms={asking.terms} isGuest />}
            {/* Someone without an account may not be able to create one. */}
            {asking.state === 'login' && !auth.user && <WhomToAsk contact={contact} isGuest />}
            {asking.state === 'unreachable' && (
                <>
                    <Text>{t('The owner cannot be reached at the moment.')}</Text>
                    <WhomToAsk contact={contact} />
                </>
            )}
            {asking.state === 'waiting' && (
                <div role="status" className="flex flex-col items-start gap-3">
                    <Text variant="strong">
                        {t('You asked for access on :date. The owner has not answered yet.', {
                            date: day(asking.created_at),
                        })}
                    </Text>
                    <TakeBack path={`/access-requests/${asking.id}`} label={t('Take the request back')} />
                </div>
            )}
            {asking.state === 'refused' && (
                <>
                    <Text variant="strong">
                        {t('The owner refused your request on :date. You can ask again from :again.', {
                            date: day(asking.decided_at),
                            again: day(asking.again_from),
                        })}
                    </Text>
                    {asking.answer && (
                        <Text className="whitespace-pre-line wrap-anywhere">
                            {t('“:text”', { text: asking.answer })}
                        </Text>
                    )}
                </>
            )}
            {asking.state === 'open' && <Question datasetId={datasetId} terms={asking.terms} />}
        </Callout>
    );
}

function WhomToAsk({ contact, isGuest }: { contact: string | null; isGuest?: boolean }) {
    if (!contact) {
        return (
            <Text>
                {isGuest
                    ? t('If you have no account, contact the institute that runs this system.')
                    : t('To ask for access, contact the institute that runs this system.')}
            </Text>
        );
    }

    return (
        <>
            <Text>{isGuest ? t('If you have no account, contact:') : t('To ask for access, contact:')}</Text>
            <Text className="whitespace-pre-line wrap-anywhere">{contact}</Text>
        </>
    );
}

function Question({ datasetId, terms, isGuest }: { datasetId: string; terms: string | null; isGuest?: boolean }) {
    const form = useForm({ name: '', email: '', reason: '', accepted: false });
    const { data, errors } = form;
    // The page of a guest stays as it is, because it must not tell who has asked.
    const [hasSent, setHasSent] = useState(false);
    const { status } = usePage().props;

    function submit(event: FormEvent) {
        event.preventDefault();
        // The terms go back word for word, so that nobody accepts others than they have read.
        form.transform(({ name, email, ...rest }) => ({ ...rest, ...(isGuest && { name, email }), terms }));
        form.post(`/datasets/${datasetId}/access-requests`, {
            preserveScroll: true,
            preserveState: true,
            // The owner may have changed the terms, and those have to be read again.
            onError: () => form.setData('accepted', false),
            onSuccess: () => setHasSent(true),
        });
    }

    if (hasSent) return <Status message={t('Thank you.')} text={status ?? undefined} />;

    return (
        <form onSubmit={submit} className="flex flex-col gap-4">
            {isGuest && (
                <>
                    <Input
                        label={t('Your name')}
                        autoComplete="name"
                        maxLength={255}
                        required
                        value={data.name}
                        onChange={(event) => form.setData('name', event.target.value)}
                        error={errors.name}
                    />
                    <Input
                        type="email"
                        label={t('Your email address')}
                        description={t('The answer goes there, and nothing before it.')}
                        autoComplete="email"
                        maxLength={255}
                        required
                        value={data.email}
                        onChange={(event) => form.setData('email', event.target.value)}
                        error={errors.email}
                    />
                </>
            )}
            <Textarea
                label={t('What do you need it for?')}
                description={
                    isGuest
                        ? t('The owner reads this with your name and your email address.')
                        : t('The owner reads this with your name and your email address, and whether you are staff.')
                }
                rows={4}
                maxLength={1000}
                required
                value={data.reason}
                onChange={(event) => form.setData('reason', event.target.value)}
                error={errors.reason}
            />
            {terms && (
                <>
                    <div className="flex flex-col gap-1">
                        <Text variant="strong">{t('Terms of the owner')}</Text>
                        <Text className="whitespace-pre-line wrap-anywhere">{terms}</Text>
                    </div>
                    <Checkbox
                        label={t('I accept these terms')}
                        checked={data.accepted}
                        onCheckedChange={(accepted) => form.setData('accepted', accepted)}
                        error={errors.accepted}
                    />
                </>
            )}
            <Button type="submit" variant="primary" disabled={form.processing} className="self-start">
                {t('Ask for access')}
            </Button>
        </form>
    );
}
