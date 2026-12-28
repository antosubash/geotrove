import { Badge, Button, Card, Heading, Input, Text } from '@fluxui-dev/react';
import { Form, Head, Link, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';
import { accessNames, type ProjectAccess } from '@/lib/project';
import { t } from '@/lib/i18n';

interface Props {
    projects: { id: string; name: string; access: ProjectAccess; is_owner: boolean }[];
}

export default function Index({ projects }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('Projects')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1}>
                        {t('Projects')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'A project groups datasets for the people who work on them. Each dataset stays with its owner, who decides what the project may show.',
                        )}
                    </Text>
                </div>

                {projects.length === 0 ? (
                    <Text>{t('You are not in a project yet.')}</Text>
                ) : (
                    <ul className="flex flex-col gap-3">
                        {projects.map((project) => (
                            <li key={project.id}>
                                <Link href={`/projects/${project.id}`} className="block">
                                    <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                        <div className="flex items-start justify-between gap-4">
                                            <Heading className="min-w-0 wrap-anywhere">{project.name}</Heading>
                                            <Badge size="sm">{t(accessNames[project.access])}</Badge>
                                        </div>
                                        <Text>{project.is_owner ? t('Yours') : t('You are a member')}</Text>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}

                <Form action="/projects" method="post" className="flex max-w-xl flex-col gap-4">
                    <Heading size="lg" level={2}>
                        {t('New project')}
                    </Heading>
                    <Input
                        name="name"
                        label={t('Name')}
                        description={t('Only you can see the project until you open it.')}
                        maxLength={255}
                        required
                    />
                    <Button type="submit" variant="primary" className="self-start">
                        {t('Create project')}
                    </Button>
                </Form>
            </div>
        </AppLayout>
    );
}
