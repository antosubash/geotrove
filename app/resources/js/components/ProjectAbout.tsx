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
    /** The one that the page shows first now. */
    leading: PresentationEntry | null;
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
    const [chosenIn, setChosenIn] = useState('');
    // It may be older than all that the list offers.
    const options = leading && !choices.some((choice) => choice.id === leading.id) ? [...choices, leading] : choices;
    // A new list or choice starts the field again, untouched.
    const field = `${leading?.id ?? ''} ${options.length}`;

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
                        {(options.length > 0 || errors.leading) && (
                            <Select
                                key={field}
                                name={chosenIn === field ? 'leading' : undefined}
                                onChange={() => setChosenIn(field)}
                                label={t('Show first')}
                                defaultValue={leading?.id ?? ''}
                                error={errors.leading}
                            >
                                <Select.Option value="">{t('None in particular')}</Select.Option>
                                {options.map((choice) => (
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
