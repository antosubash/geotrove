import { Button, Heading, Input, Text } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import PictureRow from '@/components/PictureRow';
import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';
import { accessNames, type ProjectAccess } from '@/lib/project';
import { t } from '@/lib/i18n';

interface Props {
    projects: { id: string; name: string; picture: string | null; access: ProjectAccess; is_owner: boolean }[];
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
                    <ul className="-mx-2 flex flex-col gap-1">
                        {projects.map((project) => (
                            <PictureRow
                                key={project.id}
                                href={`/projects/${project.id}`}
                                picture={project.picture}
                                title={project.name}
                                badge={t(accessNames[project.access])}
                                text={project.is_owner ? t('Yours') : t('You are a member')}
                            />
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
