import { Badge, Card, Heading, Text } from '@fluxui-dev/react';
import { Head, Link, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import Plain from '@/components/Plain';
import AppLayout from '@/layouts/AppLayout';
import { formats, t } from '@/lib/i18n';
import { type Kind, kindNames } from '@/lib/proposal';

interface Props {
    proposals: { id: string; kind: Kind; title: string; created_at: string }[];
}

export default function Index({ proposals }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('To confirm')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1}>
                        {t('To confirm')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'Your AI assistants have proposed these changes. Nothing happens until you confirm one. Each waits for a day.',
                        )}
                    </Text>
                </div>

                {proposals.length === 0 ? (
                    <Text>{t('Nothing waits for you.')}</Text>
                ) : (
                    <ul className="flex flex-col gap-3">
                        {proposals.map((proposal) => (
                            <li key={proposal.id}>
                                <Link href={`/proposals/${proposal.id}`} className="block">
                                    <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                        <div className="flex items-start justify-between gap-4">
                                            <Heading className="min-w-0">
                                                <Plain>{proposal.title}</Plain>
                                            </Heading>
                                            <Badge size="sm" className="shrink-0">
                                                {t(kindNames[proposal.kind])}
                                            </Badge>
                                        </div>
                                        <Text>
                                            {new Date(proposal.created_at).toLocaleString(formats(), {
                                                dateStyle: 'medium',
                                                timeStyle: 'short',
                                            })}
                                        </Text>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
        </AppLayout>
    );
}
