import { Button, Callout, Checkbox, Heading, Input, Text } from '@fluxui-dev/react';
import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent, ReactNode } from 'react';

import { type SeenBy, whoSees } from '@/components/Openness';
import Plain from '@/components/Plain';
import { msg, rich, t, tc } from '@/lib/i18n';
import WhatOpens, { Contents, type Opening, type OpenVersion, WHOLE_FILE } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { authorName } from '@/lib/stored';
import { calendarDay, day } from '@/lib/day';
import { licenceName } from '@/lib/licence';
import type { AgreedAccess, Offered, ProjectAccess } from '@/lib/project';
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
    on_request: Offered | null;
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
    dataset: { id: string; title: string; is_collection: boolean };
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
    edit: msg('Change these details?'),
    share: msg('Share this dataset?'),
    stop_sharing: msg('Stop sharing this dataset?'),
    release: msg('Release this version?'),
    publish: msg('Make this dataset public?'),
    delete: msg('Delete this dataset?'),
};

/** A collection of photos is not called a dataset. It cannot be released or made public this way. */
const ofCollections: Partial<Record<Change['kind'], string>> = {
    share: msg('Share this collection?'),
    stop_sharing: msg('Stop sharing this collection?'),
    delete: msg('Delete this collection?'),
};

const answers: Record<Change['kind'], string> = {
    edit: msg('Change them'),
    share: msg('Share it'),
    stop_sharing: msg('Stop sharing'),
    release: msg('Release it'),
    publish: msg('Make it public'),
    delete: msg('Delete for good'),
};

export default function Show({ proposal, seen }: Props) {
    const { change, dataset, opens, blocked } = proposal;
    const errors = usePage().props.errors as Record<string, string | undefined>;
    // The fields on this page show their own.
    const refusal = Object.entries(errors).find(([field]) => field !== 'confirmation' && field !== 'confirmed')?.[1];
    const form = useForm({ confirmation: '', confirmed: false });
    const isPublic = change.kind === 'publish';
    const question = (dataset.is_collection && ofCollections[change.kind]) || questions[change.kind];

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
            <Head title={t(question)} />

            <form onSubmit={confirm} className="flex max-w-xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t(question)}
                    </Heading>
                    <Text className="mt-2">
                        <Plain>{dataset.title}</Plain>
                    </Text>
                </div>
                {refusal && <Callout variant="danger" heading={refusal} />}
                <Callout heading={t('An AI assistant proposed this')}>
                    <Callout.Text>
                        {rich(
                            'It used your token “:token”. Text in a dataset can mislead an assistant, so confirm only what you asked for.',
                            { token: <Plain>{proposal.token}</Plain> },
                        )}
                    </Callout.Text>
                </Callout>

                <WhatChanges change={change} isCollection={dataset.is_collection} />
                {opens && (
                    <>
                        <Everything details={opens.details} />
                        <WhatOpens versions={opens.opening.versions} to={isPublic ? 'everyone' : 'them'} />
                    </>
                )}
                {isPublic && !blocked && (
                    <Checkbox
                        label={t('I have checked this list, and everyone may see and download it')}
                        checked={form.data.confirmed}
                        onCheckedChange={(confirmed) => form.setData('confirmed', confirmed)}
                        error={form.errors.confirmed}
                    />
                )}
                {change.kind === 'delete' && (
                    <Input
                        name="confirmation"
                        label={t('Type delete to confirm')}
                        autoComplete="off"
                        autoCapitalize="none"
                        required
                        value={form.data.confirmation}
                        onChange={(event) => form.setData('confirmation', event.target.value)}
                        error={form.errors.confirmation}
                    />
                )}
                {blocked && <Callout variant="warning" heading={t('You cannot confirm this now')} text={blocked} />}

                <div className="flex flex-wrap gap-3">
                    <Button
                        type="submit"
                        variant={change.kind === 'delete' ? 'danger' : 'primary'}
                        disabled={form.processing || blocked !== null || (isPublic && !form.data.confirmed)}
                    >
                        {t(answers[change.kind])}
                    </Button>
                    <Button
                        type="button"
                        disabled={form.processing}
                        onClick={() => form.delete(`/proposals/${proposal.id}`)}
                    >
                        {t('Decline')}
                    </Button>
                    <Button href={`/datasets/${dataset.id}`} variant="ghost">
                        {dataset.is_collection ? t('Open the collection') : t('Open the dataset')}
                    </Button>
                </div>
            </form>
        </AppLayout>
    );
}

const KEPT = msg('What they may do through a group, a project or a level that you agreed to stays as it is.');

/** Who sees a dataset once its owner makes it public, by what its project allows. */
const opened: Record<ProjectAccess, string> = {
    private: msg(
        'Nobody new for now, because its project is private. Everyone can see and download it as soon as the project is public.',
    ),
    shared: msg(
        'The members of its project can see and download it at once, and everyone as soon as the project is public.',
    ),
    internal: msg(
        'All staff and the members of its project can see and download it at once, and everyone as soon as the project is public.',
    ),
    public: msg('Everyone can see and download it, also people without an account, and AI assistants.'),
};

function WhatChanges({ change, isCollection }: { change: Change; isCollection: boolean }) {
    switch (change.kind) {
        case 'edit':
            return (
                <div className="flex flex-col gap-6">
                    {change.fields.map(({ name, before, after }) => (
                        <section key={name} className="flex flex-col gap-2">
                            <Heading level={2}>{t(detailNames[name])}</Heading>
                            <dl className="flex flex-col gap-2">
                                <Value label={t('Now')}>{readable(name, before)}</Value>
                                <Value label={t('Afterwards')}>{readable(name, after)}</Value>
                            </dl>
                        </section>
                    ))}
                </div>
            );
        case 'share':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label={t('With')}>{change.email}</Value>
                    <Value label={t('Now')}>{accessNow(change.now)}</Value>
                    <Value label={t('Afterwards')}>
                        {`${sharedAfterwards(change.now.has_account, change.expires_at)} ${t(KEPT)}`}
                    </Value>
                </dl>
            );
        case 'stop_sharing':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label={t('With')}>{change.email}</Value>
                    <Value label={t('Now')}>{accessNow(change.now)}</Value>
                    <Value
                        label={t('Afterwards')}
                    >{`${t('You do not share it with them personally.')} ${t(KEPT)}`}</Value>
                </dl>
            );
        case 'release':
            return (
                <section className="flex flex-col gap-4">
                    <Text>
                        {t('Everyone who can see the dataset can then open and download this.')}{' '}
                        {t('You can withdraw it later, but copies that people have downloaded stay with them.')}
                        {change.is_older && ` ${t('The newer version stays the one that people see first.')}`}
                    </Text>
                    <dl className="flex flex-col gap-2">
                        <Value label={t('Dataset')}>{levelNow(change.now)}</Value>
                        <Value label={t('Version')}>{String(change.version.number)}</Value>
                        <Value label={t('File')}>{`${change.version.name} · ${change.version.size}`}</Value>
                        {change.version.change_note && <Value label={t('Changed')}>{change.version.change_note}</Value>}
                    </dl>
                    <div className="flex flex-col gap-2">
                        <Contents version={change.version} />
                        <Text>
                            {t('The download is the file as it was uploaded.')} {t(WHOLE_FILE)}
                        </Text>
                    </div>
                </section>
            );
        case 'publish':
            return (
                <dl className="flex flex-col gap-2">
                    <Value label={t('Now')}>{levelNow(change.now)}</Value>
                    <Value label={t('Afterwards')}>
                        {`${t(opened[change.project ?? 'public'])} ${t(
                            'The people you share it with keep their access. Copies that are downloaded stay with those who have them.',
                        )}`}
                    </Value>
                </dl>
            );
        case 'delete':
            return (
                <Text>
                    {isCollection
                        ? t(
                              'This removes the page, the map and every file of the collection, for you and everyone else.',
                          )
                        : t(
                              'This removes the page, the map and every file of the dataset, for you and everyone else.',
                          )}{' '}
                    <strong>{t('It cannot be undone.')}</strong>{' '}
                    {t('It has :versions, and you share it with :people and :groups.', {
                        versions: tc(change.versions, ':count version', ':count versions'),
                        people: tc(change.people, ':count person', ':count people'),
                        groups: tc(change.groups, ':count group', ':count groups'),
                    })}
                </Text>
            );
    }
}

function readable(name: DetailName, value: string | null): string | null {
    if (value === null) return null;
    if (name === 'licence') return licenceName(value);
    if (name === 'authors') return value.split('\n').map(authorName).join('\n');

    return name === 'covers_from' || name === 'covers_to' ? calendarDay(value) : value;
}

function levelNow({ seen_by, agreed_access, public_from, on_request }: Level): string {
    return whoSees(seen_by, agreed_access, public_from, on_request).join(' ');
}

function accessNow({ has_account, role, until, invited_as }: Access): string {
    if (role === 'editor') {
        return until
            ? t('Can see and change it, until :date', { date: day(until) })
            : t('Can see and change it, without an end date');
    }
    if (role) {
        return until
            ? t('Can see it, but not change it, until :date', { date: day(until) })
            : t('Can see it, but not change it, without an end date');
    }
    if (invited_as) {
        return invited_as === 'editor'
            ? t('Invited to see and change it, and has not answered yet')
            : t('Invited to see it, and has not answered yet');
    }

    return has_account ? t('You do not share it with them personally') : t('Has no account, and is not invited');
}

/** What a share would give. */
function sharedAfterwards(hasAccount: boolean, expiresAt: string | null): string {
    const what = hasAccount
        ? t('Can see it, but not change it')
        : t('Gets an invitation by email. After accepting it, they can see it, but not change it');
    const how = expiresAt ? t('until :date', { date: day(expiresAt) }) : t('without an end date');

    return `${what}, ${how}.`;
}

/** All details, because the assistant may have changed any of them on its own. */
function Everything({ details }: { details: Details }) {
    const filled = Object.entries(detailNames).filter(([name]) => details[name as DetailName]);

    return (
        <section className="flex flex-col gap-2">
            <Heading level={2}>{t('The details that they will see')}</Heading>
            <dl className="flex flex-col gap-2">
                {filled.map(([name, label]) => (
                    <Value key={name} label={t(label)}>
                        {readable(name as DetailName, details[name as DetailName])}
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
                {children ? <Plain>{children}</Plain> : t('Nothing')}
            </dd>
        </div>
    );
}
