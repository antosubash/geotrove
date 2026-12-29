import { Button, Heading, Input, Modal, Radio, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import type { ProjectAccess } from '@/lib/project';
import { t, tc } from '@/lib/i18n';

interface Props {
    project: { id: string; name: string; access: ProjectAccess };
    /** How many maps, stories and dashboards are published in it. */
    published: number;
}

/** The name of a project, who can open it, and its end. Only its owner is given this. */
export default function ProjectSettings({ project, published }: Props) {
    const url = `/projects/${project.id}`;

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                {t('Settings')}
            </Heading>
            <Form action={url} method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-4">
                <Input name="name" label={t('Name')} defaultValue={project.name} maxLength={255} required />
                <Button type="submit" className="self-start">
                    {t('Save name')}
                </Button>
            </Form>
            <Form action={url} method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-4">
                <Radio.Group
                    name="access"
                    label={t('Who can open the project')}
                    description={t('It shows a dataset to no more people than the owner of that dataset agreed to.')}
                    defaultValue={project.access}
                >
                    <Radio
                        value="private"
                        label={t('Only you')}
                        description={t('Members lose what they saw through it.')}
                    />
                    <Radio value="shared" label={t('Members')} />
                    <Radio
                        value="internal"
                        label={t('Members and all staff')}
                        description={t(
                            'Staff of the institute see its name, your name and the datasets in it that are open to them.',
                        )}
                    />
                    <Radio
                        value="public"
                        label={t('Everyone')}
                        description={t(
                            'Also people without an account. They see its name, your name and the public datasets in it.',
                        )}
                    />
                </Radio.Group>
                <Button type="submit" className="self-start">
                    {t('Save access')}
                </Button>
            </Form>

            <Modal
                trigger={
                    <Button variant="danger" className="self-start">
                        {t('Delete the project')}
                    </Button>
                }
                aria-label={t('Delete the project')}
                className="w-full max-w-lg"
            >
                <Form action={url} method="delete" className="flex flex-col gap-6">
                    <div className="flex flex-col gap-2">
                        <Heading size="lg" level={2}>
                            {t('Delete the project?')}
                        </Heading>
                        <Text>
                            {t(
                                'Its datasets stay with their owners. Nobody sees them through the project any more, and their owners get an email. You cannot undo this.',
                            )}
                        </Text>
                        {published > 0 && (
                            <Text>
                                {tc(
                                    published,
                                    ':count map, story or dashboard is published here. It is taken down, and its author keeps the draft.',
                                    ':count maps, stories and dashboards are published here. They are taken down, and their authors keep the drafts.',
                                )}
                            </Text>
                        )}
                    </div>
                    <div className="flex flex-wrap justify-end gap-3">
                        <Modal.Close>
                            <Button variant="ghost">{t('Cancel')}</Button>
                        </Modal.Close>
                        <Button type="submit" variant="danger">
                            {t('Delete for good')}
                        </Button>
                    </div>
                </Form>
            </Modal>
        </section>
    );
}
