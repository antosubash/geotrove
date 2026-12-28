import { Button, Heading, Table, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import Person from '@/components/Person';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';

type Details = { by: string } & (
    | { kind: 'member_added' | 'member_removed'; group: string; person: string; email: string }
    | { kind: 'group_renamed'; group: string; before: string }
    | { kind: 'group_deleted'; group: string }
);

interface Group {
    name: string;
    members: { name: string; email: string; added_by: string | null; added_at: string }[];
}

interface Line {
    action: 'download' | 'open' | 'group_change';
    name: string | null;
    guest: boolean;
    version: number | null;
    through: 'browser' | 'script' | 'assistant';
    /** Set for what an administrator did. */
    details: Details | null;
    attached: boolean;
    attachment: string | null;
    at: string;
    times: number;
}

interface Props {
    dataset: { id: string; title: string };
    entries: { data: Line[]; prev_page_url: string | null; next_page_url: string | null };
    /** Those that can open the dataset now. */
    groups: Group[];
}

export default function Log({ dataset, entries, groups }: Props) {
    return (
        <AppLayout>
            <Head title={`Access log of ${dataset.title}`} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        Access log
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
                </div>

                <Text>
                    Who opened the dataset or downloaded its file, newest first, also with a script or through an AI
                    assistant. Of your own use, only downloads are listed. When an administrator changes a group that
                    the dataset is open to, that is listed too.
                </Text>

                {entries.data.length === 0 ? (
                    <Text>Nothing to show.</Text>
                ) : (
                    <Table>
                        <Table.Columns>
                            <Table.Column>Who</Table.Column>
                            <Table.Column className="max-sm:hidden">What</Table.Column>
                            <Table.Column className="max-sm:hidden">When</Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {entries.data.map((line, index) => (
                                <Table.Row key={index}>
                                    <Table.Cell variant="strong" className="whitespace-normal wrap-anywhere">
                                        {who(line)}
                                        <Text size="sm" className="sm:hidden">
                                            {what(line)} · {when(line)}
                                        </Text>
                                    </Table.Cell>
                                    <Table.Cell className="whitespace-normal wrap-anywhere max-sm:hidden">
                                        {what(line)}
                                    </Table.Cell>
                                    <Table.Cell className="whitespace-normal max-sm:hidden">{when(line)}</Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                )}

                <div className="flex flex-wrap gap-3">
                    {entries.prev_page_url && <Button href={entries.prev_page_url}>Newer</Button>}
                    {entries.next_page_url && <Button href={entries.next_page_url}>Older</Button>}
                    <Button href={`/datasets/${dataset.id}`} variant="ghost">
                        Back to the dataset
                    </Button>
                </div>

                {groups.length > 0 && <Groups groups={groups} />}
            </div>
        </AppLayout>
    );
}

function Groups({ groups }: { groups: Group[] }) {
    return (
        <section className="flex flex-col gap-4">
            <div>
                <Heading size="lg" level={2}>
                    People in groups
                </Heading>
                <Text className="mt-2">
                    Everyone who can open the dataset through a group now. Administrators choose who is in a group.
                </Text>
            </div>
            {groups.map((group) => (
                <div key={group.name}>
                    <Heading level={3} className="wrap-anywhere">
                        {group.name}
                    </Heading>
                    {group.members.length === 0 ? (
                        <Text className="mt-2">Nobody is in this group.</Text>
                    ) : (
                        <ul className="mt-2 divide-y divide-zinc-200 dark:divide-zinc-700">
                            {group.members.map((member) => (
                                <li key={member.email} className="py-3">
                                    <Person name={member.name} email={member.email} />
                                    <Text size="sm" className="wrap-anywhere">
                                        {member.added_by ? `Added by ${member.added_by} on ` : 'Since '}
                                        {day(member.added_at)}
                                    </Text>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            ))}
        </section>
    );
}

function who(line: Line): string {
    if (line.guest) return 'Guests';
    if (line.details) return line.details.by;

    return line.name ?? 'A deleted account';
}

function what(line: Line): string {
    if (line.details) return changed(line.details);

    const action = line.action === 'download' ? 'Downloaded' : 'Opened';
    const file = line.attached ? ` ${line.attachment ?? 'an attached file'} of` : '';
    const version = line.version === null ? '' : ` version ${line.version}`;
    const way = { browser: '', script: ' with a script', assistant: ' through an AI assistant' }[line.through];
    const times = line.times > 1 ? `, ${line.times} times` : '';

    return `${action}${file}${version}${way}${times}`;
}

function changed(details: Details): string {
    switch (details.kind) {
        case 'member_added':
            return `Administrator: added ${details.person} (${details.email}) to the group “${details.group}”`;
        case 'member_removed':
            return `Administrator: removed ${details.person} (${details.email}) from the group “${details.group}”`;
        case 'group_renamed':
            return `Administrator: renamed the group “${details.before}” to “${details.group}”`;
        case 'group_deleted':
            return `Administrator: deleted the group “${details.group}”`;
    }
}

/** Guests are counted for a whole day in UTC, so their lines have no time. */
function when(line: Line): string {
    return line.guest
        ? new Date(line.at).toLocaleDateString(undefined, { dateStyle: 'medium', timeZone: 'UTC' })
        : new Date(line.at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}
