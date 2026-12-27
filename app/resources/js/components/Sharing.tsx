import { Button, Callout, Heading, Input, Text } from '@fluxui-dev/react';
import { Form, usePage } from '@inertiajs/react';

import { endOfDay, today } from '@/lib/end-of-day';

export interface Grant {
    id: number;
    name: string;
    email: string;
    expires_at: string | null;
}

/** Who else can see the dataset. Only its owner is given this. */
export default function Sharing({ datasetId, grants }: { datasetId: string; grants: Grant[] }) {
    const { status } = usePage().props;
    const url = `/datasets/${datasetId}/grants`;

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Sharing
            </Heading>
            {status && <Callout variant="success" heading={status} />}

            {grants.length === 0 ? (
                <Text>Only you can see this dataset.</Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {grants.map((grant) => (
                        <li key={grant.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {grant.name}
                                </Text>
                                <Text className="wrap-anywhere">{grant.email}</Text>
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

            <Form
                action={url}
                method="post"
                options={{ preserveScroll: true }}
                resetOnSuccess
                transform={(data) => ({ ...data, expires_at: endOfDay(String(data.expires_at ?? '')) })}
                className="flex flex-col gap-4"
            >
                <Input
                    name="email"
                    type="email"
                    label="Email address"
                    description="They need an account with a confirmed email address."
                    required
                />
                <Input
                    name="expires_at"
                    type="date"
                    label="Last day of access"
                    badge="Optional"
                    description="Leave empty to share without an end date."
                    min={today()}
                />
                <Button type="submit" className="self-start">
                    Share
                </Button>
            </Form>
        </section>
    );
}

function until(expiresAt: string): string {
    const end = new Date(expiresAt);
    const day = end.toLocaleDateString(undefined, { dateStyle: 'medium' });

    return end.getTime() <= Date.now() ? `Access ended on ${day}` : `Until ${day}`;
}
