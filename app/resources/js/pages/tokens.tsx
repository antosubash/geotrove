import { Badge, Button, Callout, Heading, Input, Radio, Select, Separator, Switch, Text } from '@fluxui-dev/react';
import { Form, Head, router, useHttp, usePage } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';

import Status from '@/components/Status';
import CopyField from '@/components/CopyField';
import AppLayout from '@/layouts/AppLayout';

type Holder = 'script' | 'assistant';

interface Token {
    id: number;
    name: string;
    holder: Holder;
    may_write: boolean;
    last_used_at: string | null;
    expires_at: string | null;
    has_expired: boolean;
}

export default function Tokens({ tokens }: { tokens: Token[] }) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title="Access tokens" />

            <div className="flex max-w-xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        Access tokens
                    </Heading>
                    <Text className="mt-2">
                        A token lets a program use Geotrove in your name. Keep it as safe as your password. It works
                        until its last day or until you end it here, also after you change your password.
                    </Text>
                </div>
                <Status message={status} />

                <NewToken />

                <Separator />

                <Heading size="lg" level={2}>
                    Your tokens
                </Heading>
                {tokens.length === 0 ? (
                    <Text>You have no tokens.</Text>
                ) : (
                    <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                        {tokens.map((token) => (
                            <li key={token.id} className="flex items-center justify-between gap-4 py-3">
                                <div className="min-w-0">
                                    <Text variant="strong" className="wrap-anywhere">
                                        {token.name}
                                    </Text>
                                    <div className="my-1 flex flex-wrap gap-2">
                                        <Badge size="sm">
                                            {token.holder === 'assistant' ? 'AI assistant' : 'Script'}
                                        </Badge>
                                        <Badge size="sm">{token.may_write ? 'Read and write' : 'Read only'}</Badge>
                                    </div>
                                    <Text size="sm">
                                        {token.expires_at &&
                                            `${token.has_expired ? 'Ended on' : 'Works until'} ${day(token.expires_at)} · `}
                                        {token.last_used_at ? `Last used on ${day(token.last_used_at)}` : 'Never used'}
                                    </Text>
                                </div>
                                <Form action={`/tokens/${token.id}`} method="delete" options={{ preserveScroll: true }}>
                                    <Button type="submit" size="sm" aria-label={`End the token ${token.name}`}>
                                        {token.has_expired ? 'Remove' : 'End'}
                                    </Button>
                                </Form>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
        </AppLayout>
    );
}

function NewToken() {
    const form = useHttp<{ name: string; holder: Holder; may_write: boolean; days: string }, { token: string }>({
        name: '',
        holder: 'script',
        may_write: false,
        days: '30',
    });
    // Only here, never in the page's props: the browser keeps those in its history.
    const [secret, setSecret] = useState<string>();
    const [failure, setFailure] = useState<string>();

    function submit(event: FormEvent) {
        event.preventDefault();
        setSecret(undefined);
        setFailure(undefined);
        form.post('/tokens', {
            onSuccess: ({ token }) => {
                setSecret(token);
                form.reset();
                router.reload({ only: ['tokens'] });
            },
            // Wrong fields show their own message.
            onHttpException: ({ status }) =>
                setFailure(
                    status === 429
                        ? 'You have created many tokens. Try again in a minute.'
                        : 'The token could not be created. Reload the page and try again.',
                ),
            onNetworkError: () => setFailure('The server cannot be reached. Try again.'),
        }).catch(() => {});
    }

    return (
        <form onSubmit={submit} className="flex flex-col gap-6">
            <Heading size="lg" level={2}>
                New token
            </Heading>
            <Input
                name="name"
                label="Name"
                description="What will use it, such as “Nightly import”."
                maxLength={255}
                required
                value={form.data.name}
                onChange={(event) => form.setData('name', event.target.value)}
                error={form.errors.name}
            />
            <Radio.Group
                label="For"
                value={form.data.holder}
                onValueChange={(holder) => form.setData('holder', holder as Holder)}
                error={form.errors.holder}
            >
                <Radio value="script" label="A script" description="It sees and does what you can." />
                <Radio
                    value="assistant"
                    label="An AI assistant"
                    description="It sees public datasets and those whose owner lets AI assistants read them, and changes those of yours that nobody else can open, now or from a day already set. A file that it uploads to your other datasets waits until you release it. Other changes, sharing and deleting wait until you confirm them here."
                />
            </Radio.Group>
            <Switch
                label="May make changes"
                description="Without this, it can only read."
                checked={form.data.may_write}
                onCheckedChange={(mayWrite) => form.setData('may_write', mayWrite)}
            />
            <Select
                label="Works for"
                value={form.data.days}
                onValueChange={(days) => form.setData('days', days)}
                error={form.errors.days}
            >
                <Select.Option value="7">7 days</Select.Option>
                <Select.Option value="30">30 days</Select.Option>
                <Select.Option value="90">90 days</Select.Option>
                <Select.Option value="365">1 year</Select.Option>
            </Select>
            <Button type="submit" variant="primary" className="self-start" disabled={form.processing}>
                Create token
            </Button>

            {failure && <Callout variant="danger" heading={failure} />}
            {secret && (
                <div className="flex flex-col gap-3">
                    {/* Without the field, whose "Copied" would have the whole block read out again. */}
                    <div role="status">
                        <Callout
                            variant="success"
                            heading="Copy the token now"
                            text="You cannot see it again after you leave this page."
                        />
                    </div>
                    <CopyField label="Token" value={secret} />
                </div>
            )}
        </form>
    );
}

function day(moment: string): string {
    return new Date(moment).toLocaleDateString(undefined, { dateStyle: 'medium' });
}
