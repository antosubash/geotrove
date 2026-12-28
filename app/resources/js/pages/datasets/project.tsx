import { Button, Callout, Checkbox, Heading, Link, Radio, Select, Text } from '@fluxui-dev/react';
import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

import WhatOpens, { type Opening } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { type Agreed, levels, needsConfirmation, STAYS } from '@/lib/openness';
import type { AgreedAccess, ProjectAccess } from '@/lib/project';

interface Project {
    id: string;
    name: string;
    access: ProjectAccess;
}

interface Props {
    dataset: { id: string; title: string; agreed_access: AgreedAccess | null; is_in_project: boolean };
    /** Its project, if the owner of the dataset may still open that. */
    project: Project | null;
    /** Those that they may put it into. */
    projects: Project[];
    may_open_further: boolean;
    opening: Opening;
}

/** Starts again after each change, so that the form shows what is stored. */
export default function DatasetProject(props: Props) {
    const { dataset, project } = props;

    return (
        <AppLayout>
            <Head title={`Project and access of ${dataset.title}`} />
            <ProjectForm key={`${project?.id} ${dataset.is_in_project} ${dataset.agreed_access}`} {...props} />
        </AppLayout>
    );
}

function ProjectForm({ dataset, project, projects, may_open_further, opening }: Props) {
    const { status } = usePage().props;
    const now = {
        project: !dataset.is_in_project ? '' : may_open_further && project ? project.id : STAYS,
        agreed: dataset.agreed_access ?? ('' as const),
        mayOpenFurther: may_open_further,
    };
    const form = useForm({ project: now.project, agreed_access: now.agreed as Agreed, confirmed: false });
    const { data, errors } = form;

    const offered = levels(data.project, now);
    const chosen = projects.find(({ id }) => id === data.project) ?? (data.project === STAYS ? project : null);
    const toStaff = data.agreed_access === 'internal';
    const asks = needsConfirmation(data.project, data.agreed_access, now);

    function choose(next: string) {
        const allowed = levels(next, now);
        // What was agreed for one project says nothing about another.
        const agreed = next === now.project ? now.agreed : '';
        form.setData({ project: next, agreed_access: allowed.includes(agreed) ? agreed : '', confirmed: false });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        form.transform(({ project: wanted, agreed_access, confirmed }) => ({
            ...(wanted === STAYS ? {} : { project: wanted }),
            agreed_access,
            ...(asks ? { confirmed, versions: opening.versions.map(({ id }) => id) } : {}),
        }));
        form.patch(`/datasets/${dataset.id}/project`, {
            preserveScroll: true,
            // The list may have changed, and then it has to be checked again.
            onError: () => form.setData('confirmed', false),
        });
    }

    return (
        <form onSubmit={submit} className="flex max-w-xl flex-col gap-6">
            <div>
                <Heading size="xl" level={1}>
                    Project and access
                </Heading>
                <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
            </div>
            {status && <Callout variant="success" heading={status} />}

            <Select
                label="Project"
                description="Others see at most what you agree to here, whatever the owner of the project does."
                value={data.project}
                onValueChange={(next) => choose(String(next ?? ''))}
                error={errors.project}
            >
                <Select.Option value="">No project</Select.Option>
                {now.project === STAYS && (
                    <Select.Option value={STAYS}>{project?.name ?? 'A project that you cannot open now'}</Select.Option>
                )}
                {projects.map(({ id, name }) => (
                    <Select.Option key={id} value={id}>
                        {name}
                    </Select.Option>
                ))}
            </Select>
            {projects.length === 0 && (
                <Text>
                    You can add datasets to <Link href="/projects">your own projects</Link>, and to those where you are
                    a contributor.
                </Text>
            )}

            {data.project === '' && now.project !== '' && (
                <Callout
                    heading="The dataset will be held back"
                    text="Members of the project will no longer see it, and neither will staff or the public. You can open it again afterwards."
                />
            )}
            {data.project === STAYS && (
                <Callout
                    heading="You cannot open it further in this project"
                    text="You may not put datasets there now. You can still close this one or take it out."
                />
            )}

            <Radio.Group
                label="Who may see it"
                description="The people you share the dataset with yourself always do."
                value={data.agreed_access}
                onValueChange={(next) => form.setData({ ...data, agreed_access: next as Agreed, confirmed: false })}
                error={errors.agreed_access}
            >
                {offered.includes('') && <Radio value="" label="Nobody else" />}
                {offered.includes('shared') && (
                    <Radio
                        value="shared"
                        label="Members of the project"
                        description={
                            chosen?.access === 'private' ? 'Once its owner opens the project to them.' : undefined
                        }
                    />
                )}
                {offered.includes('internal') && (
                    <Radio
                        value="internal"
                        label="All staff of the institute"
                        description={
                            chosen && chosen.access !== 'internal' && chosen.access !== 'public'
                                ? 'As soon as the project is open to staff. Until then, at most its members.'
                                : `${chosen ? 'And members of the project. ' : ''}Their AI assistants can read it only if you let assistants read this dataset.`
                        }
                    />
                )}
                {offered.includes('public') && (
                    <Radio
                        value="public"
                        label="Everyone"
                        description={
                            chosen && chosen.access !== 'public'
                                ? 'As soon as the project is public. Until then, only those the project is open to.'
                                : 'Also people without an account, and AI assistants. Copies that they download stay with them.'
                        }
                    />
                )}
            </Radio.Group>

            {asks &&
                (opening.blocked ? (
                    <Callout variant="warning" heading="This cannot be opened yet" text={opening.blocked} />
                ) : (
                    <>
                        <WhatOpens versions={opening.versions} to={toStaff ? 'staff' : 'everyone'} />
                        <Checkbox
                            label={`I have checked this list, and ${toStaff ? 'all staff' : 'everyone'} may see and download it`}
                            checked={data.confirmed}
                            onCheckedChange={(confirmed) => form.setData('confirmed', confirmed)}
                            error={errors.confirmed}
                        />
                    </>
                ))}

            <div className="flex flex-wrap gap-3">
                <Button
                    type="submit"
                    variant="primary"
                    disabled={form.processing || (asks && (opening.blocked !== null || !data.confirmed))}
                >
                    Save
                </Button>
                <Button href={`/datasets/${dataset.id}`} variant="ghost">
                    Back to the dataset
                </Button>
            </div>
        </form>
    );
}
