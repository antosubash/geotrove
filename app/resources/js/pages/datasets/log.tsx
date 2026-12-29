import { Button, Heading, Table, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import AppLayout from '@/layouts/AppLayout';
import { formats, t } from '@/lib/i18n';

type Change = { by: string } & (
    | { kind: 'member_added' | 'member_removed'; group: string; person: string; email: string }
    | { kind: 'group_renamed'; group: string; before: string }
    | { kind: 'group_deleted'; group: string }
    | { kind: 'owner_changed'; from: string; from_email: string; to: string; to_email: string }
    | { kind: 'opened'; reason: string }
    | { kind: 'photo_withheld' | 'photo_shown_again' | 'photo_deleted' | 'reported_photo_opened'; photo: string }
);

/** The group that lets someone in, and who added them to it. */
interface ThroughGroup {
    by: string;
    kind: 'through_group';
    group: string;
}

interface Line {
    action:
        | 'download'
        | 'open'
        | 'group_change'
        | 'owner_change'
        | 'admin_open'
        | 'withhold'
        | 'show_again'
        | 'delete_photo'
        | 'admin_open_photo'
        | 'draft'
        | 'draft_outside';
    name: string | null;
    guest: boolean;
    version: number | null;
    through: 'browser' | 'script' | 'assistant';
    /** What an administrator did, how they let this person in, or what was decided about a photo. */
    details: Change | ThroughGroup | null;
    attached: boolean;
    attachment: string | null;
    pictured: boolean;
    photo: string | null;
    at: string;
    times: number;
}

interface Props {
    dataset: { id: string; title: string; is_collection: boolean };
    entries: { data: Line[]; prev_page_url: string | null; next_page_url: string | null };
}

export default function Log({ dataset, entries }: Props) {
    return (
        <AppLayout>
            <Head title={t('Access log of :title', { title: dataset.title })} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Access log')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
                </div>

                <Text>
                    {dataset.is_collection
                        ? t(
                              'Who opened the collection or downloaded its files, newest first, also with a script or through an AI assistant. Of your own use, only downloads are listed. When an administrator gives the collection to a new owner, or changes a group that it is open to, that is listed too, as are photos that someone withholds, shows again or deletes, and reported photos that an administrator looks at. Requests of editors for a draft of the details by AI are listed as well.',
                          )
                        : t(
                              'Who opened the dataset or downloaded its file, newest first, also with a script or through an AI assistant. Of your own use, only downloads are listed. When an administrator opens the dataset for an hour, gives it to a new owner, or changes a group that it is open to, that is listed too, as are photos that someone withholds, shows again or deletes, and reported photos that an administrator looks at. Requests of editors for a draft of the details by AI are listed as well.',
                          )}
                </Text>

                {entries.data.length === 0 ? (
                    <Text>{t('Nothing to show.')}</Text>
                ) : (
                    <Table ref={scrollsByKeyboard}>
                        <Table.Columns>
                            <Table.Column>{t('Who')}</Table.Column>
                            <Table.Column className="max-sm:hidden">{t('What')}</Table.Column>
                            <Table.Column className="max-sm:hidden">{t('When')}</Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {entries.data.map((line, index) => (
                                <Table.Row key={index}>
                                    <Table.Cell variant="strong" className="whitespace-normal wrap-anywhere">
                                        {who(line)}
                                        <Text size="sm" className="sm:hidden">
                                            {what(line, dataset.is_collection)} · {when(line)}
                                        </Text>
                                    </Table.Cell>
                                    <Table.Cell className="whitespace-normal wrap-anywhere max-sm:hidden">
                                        {what(line, dataset.is_collection)}
                                    </Table.Cell>
                                    <Table.Cell className="whitespace-normal max-sm:hidden">{when(line)}</Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                )}

                <div className="flex flex-wrap gap-3">
                    {entries.prev_page_url && <Button href={entries.prev_page_url}>{t('Newer')}</Button>}
                    {entries.next_page_url && <Button href={entries.next_page_url}>{t('Older')}</Button>}
                    <Button href={`/datasets/${dataset.id}`} variant="ghost">
                        {dataset.is_collection ? t('Back to the collection') : t('Back to the dataset')}
                    </Button>
                </div>
            </div>
        </AppLayout>
    );
}

function who(line: Line): string {
    if (line.guest) return t('Guests');
    if (line.details && line.details.kind !== 'through_group') return line.details.by;

    return line.name ?? t('A deleted account');
}

function what(line: Line, isCollection: boolean): string {
    if (line.details && line.details.kind !== 'through_group') return changed(line.details, isCollection);

    const action = actionOf(line);
    const version = line.version === null ? '' : t('version :number', { number: line.version });
    const file = line.attached ? (line.attachment ?? t('an attached file')) : line.pictured ? photoOf(line) : null;
    // A draft is about the dataset, whichever version its facts came from.
    const isDraft = line.action === 'draft' || line.action === 'draft_outside';
    const object = isDraft ? '' : file === null ? version : `${t(':name of', { name: file })} ${version}`.trim();
    const what = object ? t(':action :object', { action, object }) : action;
    const way = {
        browser: '',
        script: ` ${t('with a script')}`,
        assistant: ` ${t('through an AI assistant')}`,
    }[line.through];
    const times = line.times > 1 ? `, ${t(':count times', { count: line.times })}` : '';
    const group = line.details
        ? `, ${t('in the group “:group”, added by :name', { group: line.details.group, name: line.details.by })}`
        : '';

    return `${what}${way}${times}${group}`;
}

function actionOf(line: Line): string {
    switch (line.action) {
        case 'download':
            return t('Downloaded');
        case 'draft':
            return t("Asked the institute's own AI for a draft of the details");
        case 'draft_outside':
            return t('Asked AI outside the institute for a draft of the details');
        default:
            return t('Opened');
    }
}

function changed(details: Change, isCollection: boolean): string {
    switch (details.kind) {
        case 'member_added':
            return t('Administrator: added :person (:email) to the group “:group”', details);
        case 'member_removed':
            return t('Administrator: removed :person (:email) from the group “:group”', details);
        case 'group_renamed':
            return t('Administrator: renamed the group “:before” to “:group”', details);
        case 'group_deleted':
            return t('Administrator: deleted the group “:group”', details);
        case 'owner_changed':
            return isCollection
                ? t('Administrator: moved the collection from :from (:from_email) to :to (:to_email)', details)
                : t('Administrator: moved the dataset from :from (:from_email) to :to (:to_email)', details);
        case 'opened':
            return t('Administrator: opened the dataset for one hour. Reason: :reason', details);
        case 'photo_withheld':
            return t('Withheld the photo :photo', details);
        case 'photo_shown_again':
            return t('Stopped withholding the photo :photo', details);
        case 'photo_deleted':
            return t('Deleted the photo :photo', details);
        case 'reported_photo_opened':
            return t('Administrator: looked at the photo :photo, which someone had reported', details);
    }
}

function photoOf(line: Line): string {
    return line.photo ?? t('a photo that is gone');
}

/** Guests are counted for a whole day in UTC, so their lines have no time. */
function when(line: Line): string {
    return line.guest
        ? new Date(line.at).toLocaleDateString(formats(), { dateStyle: 'medium', timeZone: 'UTC' })
        : new Date(line.at).toLocaleString(formats(), { dateStyle: 'medium', timeStyle: 'short' });
}
