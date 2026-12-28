import { Button, Heading, Input, Radio, Text } from '@fluxui-dev/react';
import { Form, usePage } from '@inertiajs/react';
import { useState } from 'react';

import Status from '@/components/Status';
import Recipient from '@/components/Recipient';
import { isOver, until } from '@/lib/access-end';
import { day } from '@/lib/day';
import { endOfDay, today } from '@/lib/end-of-day';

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
                <Heading size="lg" level={2}>
                    Sharing
                </Heading>
                <Button href={`/datasets/${datasetId}/log`} size="sm">
                    Access log
                </Button>
            </div>
            <Status message={status} />

            {grants.length === 0 ? (
                <Text>You have not shared this {isCollection ? 'collection' : 'dataset'} with anyone yourself.</Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {grants.map((grant) => (
                        <li key={grant.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {grant.name}
                                </Text>
                                <Text className="wrap-anywhere">{grant.email ?? 'Group'}</Text>
                                <Text size="sm">
                                    {roles[grant.role]}
                                    {grant.expires_at && ` · ${until(grant.expires_at)}`}
                                </Text>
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
                                    <Text size="sm">{roles[invitation.role]}</Text>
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
                    description="Someone without an account can be invited by email. To change a role or a date, share with the same person again."
                    onAddress={(address) => {
                        setAddress(address);
                        setIsInviting(false);
                    }}
                />
                <Radio.Group name="role" label="Role" defaultValue="viewer">
                    <Radio
                        value="viewer"
                        label="Viewer"
                        description={
                            isCollection
                                ? 'Sees the photos that are checked, without their file names.'
                                : 'Sees and downloads the dataset.'
                        }
                    />
                    <Radio
                        value="editor"
                        label="Editor"
                        description={
                            isCollection
                                ? 'Can also check, cover, withhold and place photos, add more, and change the details. A photo that an editor has checked is open to everyone who sees the collection.'
                                : 'Can also change its details and map style, and upload and release files. What an editor releases, everyone who sees the dataset gets.'
                        }
                    />
                </Radio.Group>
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

const roles: Record<Role, string> = { viewer: 'Viewer', editor: 'Editor' };

function linkUntil(expiresAt: string): string {
    return isOver(expiresAt)
        ? `The link expired on ${day(expiresAt)}. Invite them again to send a new one.`
        : `Not accepted yet. The link works until ${day(expiresAt)}.`;
}
