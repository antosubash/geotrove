import { Button, Heading, Input, Radio, Text } from '@fluxui-dev/react';
import { Form, usePage } from '@inertiajs/react';
import { useState } from 'react';

import { FoldHeading } from '@/components/Fold';
import Status from '@/components/Status';
import Recipient from '@/components/Recipient';
import { isOver, until } from '@/lib/access-end';
import { day } from '@/lib/day';
import { endOfDay, today } from '@/lib/end-of-day';
import { msg, t } from '@/lib/i18n';

type Role = 'viewer' | 'editor';

export interface Grant {
    id: number;
    name: string;
    /** Empty for a group. */
    email: string | null;
    role: Role;
    expires_at: string | null;
}

/** Someone who was invited and has not answered yet. */
export interface Invitation {
    id: string;
    email: string;
    role: Role;
    access_until: string | null;
    expires_at: string;
}

interface Props {
    datasetId: string;
    grants: Grant[];
    /** The names of the groups that it can be shared with. */
    groups: string[];
    invitations: Invitation[];
    isCollection?: boolean;
}

/** Who else can see the dataset. Only its owner is given this. */
export default function Sharing({ datasetId, grants, groups, invitations, isCollection }: Props) {
    const { status } = usePage().props;
    const url = `/datasets/${datasetId}/grants`;
    const invitationsUrl = `/datasets/${datasetId}/invitations`;
    // Turns true when the address has no account, and the form then sends an invitation instead.
    const [isInviting, setIsInviting] = useState(false);
    // Shown with the offer to invite, so that a mistyped address is noticed before anything is sent.
    const [address, setAddress] = useState('');

    return (
        <section className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-4">
                <FoldHeading size="lg">{t('Sharing')}</FoldHeading>
                <Button href={`/datasets/${datasetId}/log`} size="sm">
                    {t('Access log')}
                </Button>
            </div>
            <Status message={status} />

            {grants.length === 0 ? (
                <Text>
                    {isCollection
                        ? t('You have not shared this collection with anyone yourself.')
                        : t('You have not shared this dataset with anyone yourself.')}
                </Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {grants.map((grant) => (
                        <li key={grant.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {grant.name}
                                </Text>
                                <Text className="wrap-anywhere">{grant.email ?? t('Group')}</Text>
                                <Text size="sm">
                                    {t(roles[grant.role])}
                                    {grant.expires_at && ` · ${until(grant.expires_at)}`}
                                </Text>
                            </div>
                            <Form action={`${url}/${grant.id}`} method="delete" options={{ preserveScroll: true }}>
                                <Button
                                    type="submit"
                                    size="sm"
                                    aria-label={t('Remove access for :name', { name: grant.name })}
                                >
                                    {t('Remove')}
                                </Button>
                            </Form>
                        </li>
                    ))}
                </ul>
            )}

            {invitations.length > 0 && (
                <>
                    <Heading level={3}>{t('Invited')}</Heading>
                    <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                        {invitations.map((invitation) => (
                            <li key={invitation.id} className="flex items-center justify-between gap-4 py-3">
                                <div className="min-w-0">
                                    <Text variant="strong" className="wrap-anywhere">
                                        {invitation.email}
                                    </Text>
                                    <Text size="sm">{t(roles[invitation.role])}</Text>
                                    <Text size="sm">{linkUntil(invitation.expires_at)}</Text>
                                    {invitation.access_until && (
                                        <Text size="sm">
                                            {t('Access until :date', { date: day(invitation.access_until) })}
                                        </Text>
                                    )}
                                </div>
                                <Form
                                    action={`${invitationsUrl}/${invitation.id}`}
                                    method="delete"
                                    options={{ preserveScroll: true }}
                                >
                                    <Button
                                        type="submit"
                                        size="sm"
                                        aria-label={t('Withdraw the invitation for :email', {
                                            email: invitation.email,
                                        })}
                                    >
                                        {t('Withdraw')}
                                    </Button>
                                </Form>
                            </li>
                        ))}
                    </ul>
                </>
            )}

            <Form
                action={isInviting ? invitationsUrl : url}
                method="post"
                options={{ preserveScroll: true }}
                resetOnSuccess
                onSuccess={() => setIsInviting(false)}
                onError={(errors) => {
                    if (errors.invite) setIsInviting(true);
                }}
                transform={(data) => ({ ...data, expires_at: endOfDay(String(data.expires_at ?? '')) })}
                className="flex flex-col gap-4"
            >
                <Recipient
                    groups={groups}
                    label={t('Share with')}
                    description={t(
                        'Someone without an account can be invited by email. To change a role or a date, share with the same person again.',
                    )}
                    onAddress={(address) => {
                        setAddress(address);
                        setIsInviting(false);
                    }}
                />
                <Radio.Group name="role" label={t('Role')} defaultValue="viewer">
                    <Radio
                        value="viewer"
                        label={t('Viewer')}
                        description={
                            isCollection
                                ? t('Sees the photos that are checked, without their file names.')
                                : t('Sees and downloads the dataset.')
                        }
                    />
                    <Radio
                        value="editor"
                        label={t('Editor')}
                        description={
                            isCollection
                                ? t(
                                      'Can also check, cover, withhold and place photos, add more, and change the details. A photo that an editor has checked is open to everyone who sees the collection.',
                                  )
                                : t(
                                      'Can also change its details and map style, and upload and release files. What an editor releases, everyone who sees the dataset gets.',
                                  )
                        }
                    />
                </Radio.Group>
                <Input
                    name="expires_at"
                    type="date"
                    label={t('Last day of access')}
                    badge={t('Optional')}
                    description={t('Leave empty to share without an end date.')}
                    min={today()}
                />
                {isInviting && (
                    <Text role="status" className="wrap-anywhere">
                        {t(
                            'We can email an invitation to :address. They see the dataset once they have created an account.',
                            {
                                address,
                            },
                        )}
                    </Text>
                )}
                <Button type="submit" variant={isInviting ? 'primary' : undefined} className="self-start">
                    {isInviting ? t('Send invitation') : t('Share')}
                </Button>
            </Form>
        </section>
    );
}

const roles: Record<Role, string> = { viewer: msg('Viewer'), editor: msg('Editor') };

function linkUntil(expiresAt: string): string {
    return isOver(expiresAt)
        ? t('The link expired on :date. Invite them again to send a new one.', { date: day(expiresAt) })
        : t('Not accepted yet. The link works until :date.', { date: day(expiresAt) });
}
