import { Button, Callout, Checkbox, Link, Text, Textarea } from '@fluxui-dev/react';
import { useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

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

    return (
        <Callout heading={isCollection ? t('You have to ask for these photos') : t('You have to ask for this data')}>
            <Text>
                {isCollection
                    ? t('You can read about this collection here. Its owner decides who sees the photos.')
                    : t('You can read about this dataset here. Its owner decides who gets the map and the file.')}
            </Text>
            {asking.state === 'guest' && (
                <Text>
                    {auth.user
                        ? rich('To ask for access, :confirm first.', {
                              confirm: <Link href="/verify-email">{t('confirm your email address')}</Link>,
                          })
                        : rich('To ask for access, or if someone has shared it with you, :login.', {
                              login: <Link href="/login">{t('log in')}</Link>,
                          })}
                </Text>
            )}
            {/* Someone without an account may not be able to create one. */}
            {asking.state === 'guest' && !auth.user && <WhomToAsk contact={contact} isGuest />}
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
                    <TakeBack id={asking.id} />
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

function Question({ datasetId, terms }: { datasetId: string; terms: string | null }) {
    const form = useForm({ reason: '', accepted: false });
    const { data, errors } = form;

    function submit(event: FormEvent) {
        event.preventDefault();
        // The terms go back word for word, so that nobody accepts others than they have read.
        form.transform((data) => ({ ...data, terms }));
        form.post(`/datasets/${datasetId}/access-requests`, {
            preserveScroll: true,
            preserveState: true,
            // The owner may have changed the terms, and those have to be read again.
            onError: () => form.setData('accepted', false),
        });
    }

    return (
        <form onSubmit={submit} className="flex flex-col gap-4">
            <Textarea
                label={t('What do you need it for?')}
                description={t(
                    'The owner reads this with your name and your email address, and whether you are staff.',
                )}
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
