import { Button, Heading, Input, Radio, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import Recipient from '@/components/Recipient';
import { until } from '@/lib/access-end';
import { endOfDay, today } from '@/lib/end-of-day';
import { t } from '@/lib/i18n';

export interface Member {
    id: number;
    name: string;
    /** Empty for a group. */
    email: string | null;
    role: 'viewer' | 'contributor';
    expires_at: string | null;
}

interface Props {
    projectId: string;
    members: Member[];
    /** The names of the groups that can be added. */
    groups: string[];
}

/** Who is in the project. Only its owner is given this. */
export default function ProjectMembers({ projectId, members, groups }: Props) {
    const url = `/projects/${projectId}/members`;

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                {t('Members')}
            </Heading>

            {members.length === 0 ? (
                <Text>{t('Nobody else is in this project.')}</Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {members.map((member) => (
                        <li key={member.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {member.name}
                                </Text>
                                <Text className="wrap-anywhere">{member.email ?? t('Group')}</Text>
                                <Text size="sm">
                                    {member.role === 'contributor' ? t('Contributor') : t('Viewer')}
                                    {member.expires_at && ` · ${until(member.expires_at)}`}
                                </Text>
                            </div>
                            <Form action={`${url}/${member.id}`} method="delete" options={{ preserveScroll: true }}>
                                <Button
                                    type="submit"
                                    size="sm"
                                    aria-label={t('Remove :name from the project', { name: member.name })}
                                >
                                    {t('Remove')}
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
                <Recipient
                    groups={groups}
                    label={t('Who to add')}
                    description={t('To change a role or a date, add the same person again.')}
                />
                <Radio.Group name="role" label={t('Role')} defaultValue="viewer">
                    <Radio
                        value="viewer"
                        label={t('Viewer')}
                        description={t('Sees the datasets that their owners opened.')}
                    />
                    <Radio
                        value="contributor"
                        label={t('Contributor')}
                        description={t('Can also put their own datasets into the project.')}
                    />
                </Radio.Group>
                <Input
                    name="expires_at"
                    type="date"
                    label={t('Last day in the project')}
                    badge={t('Optional')}
                    description={t('Leave empty for no end date.')}
                    min={today()}
                />
                <Button type="submit" className="self-start">
                    {t('Add member')}
                </Button>
            </Form>
        </section>
    );
}
