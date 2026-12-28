import { Button, Callout, Heading, Input, Text } from '@fluxui-dev/react';
import { Form, usePage } from '@inertiajs/react';
import { useState } from 'react';

import Recipient from '@/components/Recipient';
import { isOver, until } from '@/lib/access-end';
import { day } from '@/lib/day';
import { endOfDay, today } from '@/lib/end-of-day';

export interface Grant {
    id: number;
    name: string;
    /** Empty for a group. */
    email: string | null;
    expires_at: string | null;
}

/** Someone who was invited and has not answered yet. */
export interface Invitation {
    id: string;
    email: string;
    access_until: string | null;
    expires_at: string;
}

interface Props {
    datasetId: string;
    grants: Grant[];
    /** The names of the groups that it can be shared with. */
    groups: string[];
    invitations: Invitation[];
}

/** Who else can see the dataset. Only its owner is given this. */
export default function Sharing({ datasetId, grants, groups, invitations }: Props) {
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
                <Heading size="lg" level={2}>
                    Sharing
                </Heading>
                <Button href={`/datasets/${datasetId}/log`} size="sm">
                    Access log
                </Button>
            </div>
            {status && <Callout variant="success" heading={status} />}

            {grants.length === 0 ? (
                <Text>You have not shared this dataset with anyone yourself.</Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {grants.map((grant) => (
                        <li key={grant.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {grant.name}
                                </Text>
                                <Text className="wrap-anywhere">{grant.email ?? 'Group'}</Text>
                                {grant.expires_at && <Text size="sm">{until(grant.expires_at)}</Text>}
                            </div>
                            <Form action={`${url}/${grant.id}`} method="delete" options={{ preserveScroll: true }}>
                                <Button type="submit" size="sm" aria-label={`Remove access for ${grant.name}`}>
                                    Remove
                                </Button>
                            </Form>
                        </li>
                    ))}
                </ul>
            )}

            {invitations.length > 0 && (
                <>
                    <Heading level={3}>Invited</Heading>
                    <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                        {invitations.map((invitation) => (
                            <li key={invitation.id} className="flex items-center justify-between gap-4 py-3">
                                <div className="min-w-0">
                                    <Text variant="strong" className="wrap-anywhere">
                                        {invitation.email}
                                    </Text>
                                    <Text size="sm">{linkUntil(invitation.expires_at)}</Text>
                                    {invitation.access_until && (
                                        <Text size="sm">Access until {day(invitation.access_until)}</Text>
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
                                        aria-label={`Withdraw the invitation for ${invitation.email}`}
                                    >
                                        Withdraw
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
                    label="Share with"
                    description="Someone without an account can be invited by email."
                    onAddress={(address) => {
                        setAddress(address);
                        setIsInviting(false);
                    }}
                />
                <Input
                    name="expires_at"
                    type="date"
                    label="Last day of access"
                    badge="Optional"
                    description="Leave empty to share without an end date."
                    min={today()}
                />
                {isInviting && (
                    <Text role="status" className="wrap-anywhere">
                        We can email an invitation to {address}. They see the dataset once they have created an account.
                    </Text>
                )}
                <Button type="submit" variant={isInviting ? 'primary' : undefined} className="self-start">
                    {isInviting ? 'Send invitation' : 'Share'}
                </Button>
            </Form>
        </section>
    );
}

function linkUntil(expiresAt: string): string {
    return isOver(expiresAt)
        ? `The link expired on ${day(expiresAt)}. Invite them again to send a new one.`
        : `Not accepted yet. The link works until ${day(expiresAt)}.`;
}
