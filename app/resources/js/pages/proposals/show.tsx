import { Button, Callout, Checkbox, Heading, Input, Text } from '@fluxui-dev/react';
import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent, ReactNode } from 'react';

import { type SeenBy, whoSees } from '@/components/Openness';
import Plain from '@/components/Plain';
import { t } from '@/lib/i18n';
import WhatOpens, { Contents, type Opening, type OpenVersion, WHOLE_FILE } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import type { AgreedAccess, ProjectAccess } from '@/lib/project';
import { type DetailName, detailNames } from '@/lib/proposal';

type Details = Record<DetailName, string | null>;

type Role = 'viewer' | 'editor';

/** What the owner lets someone do now, not counting groups and projects. */
interface Access {
    has_account: boolean;
    role: Role | null;
    until: string | null;
    invited_as: Role | null;
}

/** Who sees the dataset, apart from the people that the owner shares it with. */
interface Level {
    seen_by: SeenBy;
    agreed_access: AgreedAccess | null;
    public_from: string | null;
}

type Change =
    | { kind: 'edit'; fields: { name: DetailName; before: string | null; after: string | null }[] }
    | { kind: 'share'; email: string; expires_at: string | null; now: Access }
    | { kind: 'stop_sharing'; email: string; now: Access }
    | { kind: 'release'; now: Level; version: OpenVersion; is_older: boolean }
    | { kind: 'publish'; now: Level; project: ProjectAccess | null }
    | { kind: 'delete'; versions: number; people: number; groups: number };

interface Proposal {
    id: string;
    token: string;
    created_at: string;
    dataset: { id: string; title: string };
    change: Change;
    /** Only if more people will see the dataset. */
    opens: { details: Details; opening: Opening } | null;
    blocked: string | null;
}

interface Props {
    proposal: Proposal;
    /** Stands for what this page shows. The server refuses the change if the dataset is different by then. */
    seen: string;
}

const questions: Record<Change['kind'], string> = {
    edit: 'Change these details?',
    share: 'Share this dataset?',
    stop_sharing: 'Stop sharing this dataset?',
    release: 'Release this version?',
    publish: 'Make this dataset public?',
    delete: 'Delete this dataset?',
};

const answers: Record<Change['kind'], string> = {
    edit: 'Change them',
    share: 'Share it',
    stop_sharing: 'Stop sharing',
    release: 'Release it',
    publish: 'Make it public',
    delete: 'Delete for good',
};

export default function Show({ proposal, seen }: Props) {
    const { change, dataset, opens, blocked } = proposal;
    const errors = usePage().props.errors as Record<string, string | undefined>;
    // The fields on this page show their own.
    const refusal = Object.entries(errors).find(([field]) => field !== 'confirmation' && field !== 'confirmed')?.[1];
    const form = useForm({ confirmation: '', confirmed: false });
    const isPublic = change.kind === 'publish';

    function confirm(event: FormEvent) {
        event.preventDefault();
        form.transform((data) => ({ ...data, seen }));
        form.post(`/proposals/${proposal.id}/confirm`, {
            // The dataset may have changed, and then everything has to be read again.
            onError: () => form.setData({ confirmation: '', confirmed: false }),
        });
    }

    return (
        <AppLayout>
            <Head title={questions[change.kind]} />

            <form onSubmit={confirm} className="flex max-w-xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {questions[change.kind]}
                    </Heading>
                    <Text className="mt-2">
                        <Plain>{dataset.title}</Plain>
                    </Text>
                </div>
                {refusal && <Callout variant="danger" heading={refusal} />}
                <Callout heading="An AI assistant proposed this">
                    <Callout.Text>
                        It used your token “<Plain>{proposal.token}</Plain>”. Text in a dataset can mislead an
                        assistant, so confirm only what you asked for.
                    </Callout.Text>
                </Callout>

                <WhatChanges change={change} />
                {opens && (
                    <>
                        <Everything details={opens.details} />
                        <WhatOpens versions={opens.opening.versions} to={isPublic ? 'everyone' : 'them'} />
                    </>
                )}
                {isPublic && !blocked && (
                    <Checkbox
                        label="I have checked this list, and everyone may see and download it"
                        checked={form.data.confirmed}
                        onCheckedChange={(confirmed) => form.setData('confirmed', confirmed)}
                        error={form.errors.confirmed}
                    />
                )}
                {change.kind === 'delete' && (
                    <Input
                        name="confirmation"
                        label="Type delete to confirm"
                        autoComplete="off"
                        autoCapitalize="none"
                        required
                        value={form.data.confirmation}
                        onChange={(event) => form.setData('confirmation', event.target.value)}
                        error={form.errors.confirmation}
                    />
                )}
                {blocked && <Callout variant="warning" heading="You cannot confirm this now" text={blocked} />}

                <div className="flex flex-wrap gap-3">
                    <Button
                        type="submit"
                        variant={change.kind === 'delete' ? 'danger' : 'primary'}
                        disabled={form.processing || blocked !== null || (isPublic && !form.data.confirmed)}
                    >
                        {answers[change.kind]}
                    </Button>
                    <Button
                        type="button"
                        disabled={form.processing}
                        onClick={() => form.delete(`/proposals/${proposal.id}`)}
                    >
                        Decline
                    </Button>
                    <Button href={`/datasets/${dataset.id}`} variant="ghost">
                        Open the dataset
                    </Button>
                </div>
            </form>
        </AppLayout>
    );
}

const KEPT = 'What they may do through a group, a project or a level that you agreed to stays as it is.';

/** Who sees a dataset once its owner makes it public, by what its project allows. */
const opened: Record<ProjectAccess, string> = {
    private:
        'Nobody new for now, because its project is private. Everyone can see and download it as soon as the project is public.',
    shared: 'The members of its project can see and download it at once, and everyone as soon as the project is public.',
    internal:
        'All staff and the members of its project can see and download it at once, and everyone as soon as the project is public.',
    public: 'Everyone can see and download it, also people without an account, and AI assistants.',
};

function WhatChanges({ change }: { change: Change }) {
    switch (change.kind) {
        case 'edit':
            return (
                <div className="flex flex-col gap-6">
                    {change.fields.map(({ name, before, after }) => (
                        <section key={name} className="flex flex-col gap-2">
                            <Heading level={2}>{detailNames[name]}</Heading>
                            <dl className="flex flex-col gap-2">
                                <Value label="Now">{before}</Value>
                                <Value label="Afterwards">{after}</Value>
                            </dl>
                        </section>
                    ))}
                </div>
            );
        case 'share':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label="With">{change.email}</Value>
                    <Value label="Now">{accessNow(change.now)}</Value>
                    <Value label="Afterwards">
                        {`${change.now.has_account ? 'Can see it, but not change it' : 'Gets an invitation by email. After accepting it, they can see it, but not change it'}${
                            change.expires_at ? `, until ${day(change.expires_at)}` : ', without an end date'
                        }. ${KEPT}`}
                    </Value>
                </dl>
            );
        case 'stop_sharing':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label="With">{change.email}</Value>
                    <Value label="Now">{accessNow(change.now)}</Value>
                    <Value label="Afterwards">{`You do not share it with them personally. ${KEPT}`}</Value>
                </dl>
            );
        case 'release':
            return (
                <section className="flex flex-col gap-4">
                    <Text>
                        Everyone who can see the dataset can then open and download this. You can withdraw it later, but
                        copies that people have downloaded stay with them.
                        {change.is_older && ' The newer version stays the one that people see first.'}
                    </Text>
                    <dl className="flex flex-col gap-2">
                        <Value label="Dataset">{levelNow(change.now)}</Value>
                        <Value label="Version">{String(change.version.number)}</Value>
                        <Value label="File">{`${change.version.name} · ${change.version.size}`}</Value>
                        {change.version.change_note && <Value label="Changed">{change.version.change_note}</Value>}
                    </dl>
                    <div className="flex flex-col gap-2">
                        <Contents version={change.version} />
                        <Text>The download is the file as it was uploaded. {t(WHOLE_FILE)}</Text>
                    </div>
                </section>
            );
        case 'publish':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label="Now">{levelNow(change.now)}</Value>
                    <Value label="Afterwards">
                        {`${opened[change.project ?? 'public']} The people you share it with keep their access. Copies that are downloaded stay with those who have them.`}
                    </Value>
                </dl>
            );
        case 'delete':
            return (
                <Text>
                    This removes the page, the map and every file of the dataset, for you and everyone else.{' '}
                    <strong>It cannot be undone.</strong> It has {count(change.versions, 'version')}, and you share it
                    with {count(change.people, 'person', 'people')} and {count(change.groups, 'group')}.
                </Text>
            );
    }
}

function levelNow({ seen_by, agreed_access, public_from }: Level): string {
    return whoSees(seen_by, agreed_access, public_from).join(' ');
}

function accessNow({ has_account, role, until, invited_as }: Access): string {
    if (role) {
        const can = role === 'editor' ? 'Can see and change it' : 'Can see it, but not change it';

        return until ? `${can}, until ${day(until)}` : `${can}, without an end date`;
    }
    if (invited_as) {
        return `Invited to ${invited_as === 'editor' ? 'see and change it' : 'see it'}, and has not answered yet`;
    }

    return has_account ? 'You do not share it with them personally' : 'Has no account, and is not invited';
}

function count(number: number, one: string, many = `${one}s`): string {
    return `${number} ${number === 1 ? one : many}`;
}

/** All details, because the assistant may have changed any of them on its own. */
function Everything({ details }: { details: Details }) {
    const filled = Object.entries(detailNames).filter(([name]) => details[name as DetailName]);

    return (
        <section className="flex flex-col gap-2">
            <Heading level={2}>The details that they will see</Heading>
            <dl className="flex flex-col gap-2">
                {filled.map(([name, label]) => (
                    <Value key={name} label={label}>
                        {details[name as DetailName]}
                    </Value>
                ))}
            </dl>
        </section>
    );
}

function Value({ label, children }: { label: string; children: string | null }): ReactNode {
    return (
        <div className="grid gap-x-4 text-sm sm:grid-cols-[6rem_1fr]">
            <dt className="text-zinc-500 dark:text-white/70">{label}</dt>
            <dd className="min-w-0 text-zinc-800 dark:text-white">
                {children ? <Plain>{children}</Plain> : 'Nothing'}
            </dd>
        </div>
    );
}
