import { Button, Heading, Select, Textarea } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';
import type { ProjectAccess } from '@/lib/project';

interface Props {
    project: { id: string; access: ProjectAccess; about: string };
    /** All that is published in the project. */
    choices: PresentationEntry[];
    leading: string;
}

const readers: Record<ProjectAccess, () => string> = {
    private: () => t('Only you read it.'),
    shared: () => t('The members of the project read it.'),
    internal: () => t('Members and all staff read it.'),
    public: () => t('Everyone reads it, also people without an account.'),
};

/** What the page of a project says first. Only its owner is given this. */
export default function ProjectAbout({ project, choices, leading }: Props) {
    // Sent only once it was touched. A choice that is gone for now shows as none, and saving the text must not end it.
    const [chosen, setChosen] = useState(false);

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                {t('What the page shows first')}
            </Heading>
            <Form
                action={`/projects/${project.id}`}
                method="patch"
                options={{ preserveScroll: true }}
                className="flex flex-col gap-4"
            >
                {({ errors }) => (
                    <>
                        <Textarea
                            name="about"
                            label={t('About the project')}
                            description={`${readers[project.access]()} ${t('Headings, bold, italics, lists and links work as in a story.')}`}
                            defaultValue={project.about}
                            rows={6}
                            maxLength={10000}
                            error={errors.about}
                        />
                        {(choices.length > 0 || errors.leading) && (
                            <Select
                                // A new list or choice starts the field again.
                                key={`${leading} ${choices.length}`}
                                name={chosen ? 'leading' : undefined}
                                onChange={() => setChosen(true)}
                                label={t('Show first')}
                                defaultValue={leading}
                                error={errors.leading}
                            >
                                <Select.Option value="">{t('None in particular')}</Select.Option>
                                {choices.map((choice) => (
                                    <Select.Option key={choice.id} value={choice.id}>
                                        {choice.title}
                                    </Select.Option>
                                ))}
                            </Select>
                        )}
                        <Button type="submit" className="self-start">
                            {t('Save')}
                        </Button>
                    </>
                )}
            </Form>
        </section>
    );
}
