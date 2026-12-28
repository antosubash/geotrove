import { Button, Heading, Input, Radio, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import { until } from '@/lib/access-end';
import { endOfDay, today } from '@/lib/end-of-day';

export interface Member {
    id: number;
    name: string;
    email: string;
    role: 'viewer' | 'contributor';
    expires_at: string | null;
}

/** Who is in the project. Only its owner is given this. */
export default function ProjectMembers({ projectId, members }: { projectId: string; members: Member[] }) {
    const url = `/projects/${projectId}/members`;

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Members
            </Heading>

            {members.length === 0 ? (
                <Text>Nobody else is in this project.</Text>
            ) : (
                <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                    {members.map((member) => (
                        <li key={member.id} className="flex items-center justify-between gap-4 py-3">
                            <div className="min-w-0">
                                <Text variant="strong" className="wrap-anywhere">
                                    {member.name}
                                </Text>
                                <Text className="wrap-anywhere">{member.email}</Text>
                                <Text size="sm">
                                    {member.role === 'contributor' ? 'Contributor' : 'Viewer'}
                                    {member.expires_at && ` · ${until(member.expires_at)}`}
                                </Text>
                            </div>
                            <Form action={`${url}/${member.id}`} method="delete" options={{ preserveScroll: true }}>
                                <Button type="submit" size="sm" aria-label={`Remove ${member.name} from the project`}>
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
                    description="To change a role or a date, add the same person again."
                    required
                />
                <Radio.Group name="role" label="Role" defaultValue="viewer">
                    <Radio value="viewer" label="Viewer" description="Sees the datasets that their owners opened." />
                    <Radio
                        value="contributor"
                        label="Contributor"
                        description="Can also put their own datasets into the project."
                    />
                </Radio.Group>
                <Input
                    name="expires_at"
                    type="date"
                    label="Last day in the project"
                    badge="Optional"
                    description="Leave empty for no end date."
                    min={today()}
                />
                <Button type="submit" className="self-start">
                    Add member
                </Button>
            </Form>
        </section>
    );
}
