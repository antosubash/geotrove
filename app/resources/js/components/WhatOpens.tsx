import { Heading, Text } from '@fluxui-dev/react';

import { photos as countOf } from '@/lib/photos';

import Plain from './Plain';

export interface Opening {
    /** Why the dataset cannot be opened that far now. */
    blocked: string | null;
    /** Why it can be opened to staff, but not to everyone. */
    blocked_for_everyone: string | null;
    versions: OpenVersion[];
    /** Only of a collection, which has no files to list. */
    photos: OpenPhotos | null;
}

/** How many photos open. */
export interface OpenPhotos {
    /** To staff and the members of the project. */
    named: number;
    /** To everyone, which depends on the licence. */
    everyone: number;
    /** Later, as soon as someone has checked them. */
    unchecked: number;
    unchecked_for_everyone: number;
}

export interface OpenVersion {
    id: string;
    number: number;
    name: string;
    size: string;
    change_note: string | null;
    /** An AI assistant sent at least a part of the file. */
    from_assistant: boolean;
    /** Not open now, but as soon as the owner makes it available again. */
    withdrawn: boolean;
    /** It is not known what is in the file. */
    unread: boolean;
    layers: { name: string; columns: string[] }[];
    attachments: { name: string; size: string }[];
}

interface Props extends Pick<Opening, 'versions'> {
    /** Who gets it. */
    to: 'everyone' | 'staff' | 'them';
}

const headings: Record<Props['to'], string> = {
    everyone: 'What everyone will see',
    staff: 'What all staff will see',
    them: 'The files that they will see',
};

/** Everything that others get once the dataset is open to them. */
export default function WhatOpens({ versions, to }: Props) {
    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{headings[to]}</Heading>
            <Text>
                {to === 'them'
                    ? 'And your name and the map.'
                    : 'The title, the description and all other details, your name, and the map.'}
            </Text>
            {versions.map((version) => (
                <div key={version.id} className="flex flex-col gap-2">
                    <Text variant="strong" className="wrap-anywhere">
                        Version {version.number}: <Plain>{version.name}</Plain> ({version.size})
                    </Text>
                    {version.withdrawn && <Text>Withdrawn. It opens if you make it available again.</Text>}
                    {version.change_note && (
                        <Text className="wrap-anywhere">
                            What has changed: <Plain>{version.change_note}</Plain>
                        </Text>
                    )}
                    <Contents version={version} />
                </div>
            ))}
            {versions.length > 0 ? (
                <Text>
                    The download is the file as it was uploaded. {WHOLE_FILE} A file that is added later opens once you
                    or an editor releases it.
                </Text>
            ) : (
                <Text>
                    There is no file yet that others could see. The first one that you or an editor uploads opens as
                    soon as it is ready. One from an AI assistant waits until you release it.
                </Text>
            )}
        </div>
    );
}

export const WHOLE_FILE =
    'It holds everything that was in it, also layers, tables and notes that the map and this list leave out.';

/** Where the file comes from, and the columns and attachments that others get with a version. */
export function Contents({ version }: { version: OpenVersion }) {
    return (
        <>
            {version.from_assistant && (
                <Text variant="strong">
                    An AI assistant sent this file or a part of it. Check that it holds only what others may see.
                </Text>
            )}
            {version.layers.map((layer) => (
                <Text key={layer.name} className="wrap-anywhere">
                    Columns of “<Plain>{layer.name}</Plain>”: <Plain>{layer.columns.join(', ') || 'none'}</Plain>
                </Text>
            ))}
            {version.attachments.map((attachment) => (
                <Text key={attachment.name} className="wrap-anywhere">
                    Attached: <Plain>{attachment.name}</Plain> ({attachment.size})
                </Text>
            ))}
        </>
    );
}

/** How many photos of a collection others get. */
export function PhotosThatOpen({ photos, to }: { photos: OpenPhotos; to: 'everyone' | 'staff' | 'members' }) {
    const open = to === 'everyone' ? photos.everyone : photos.named;
    const kept = photos.named - open;
    const unchecked = to === 'everyone' ? photos.unchecked_for_everyone : photos.unchecked;
    const who = { everyone: 'Everyone', staff: 'All staff', members: 'The members of the project' }[to];

    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>
                {who} will see {countOf(open)}
            </Heading>
            <Text>
                And the title, the description and all other details, your name, and where the photos were taken. Nobody
                else gets an original or the name of a file.
            </Text>
            {to === 'everyone' && (
                <Text>
                    Those with a place are also in a public list, so that maps and websites elsewhere can show them,
                    with the authors that you name or else your name. If you close the collection, they are gone from
                    the list, but others may have kept copies.
                </Text>
            )}
            {kept > 0 && (
                <Text>
                    {countOf(kept)} {kept === 1 ? 'stays' : 'stay'} closed to them, because the licence does not let
                    everyone use {kept === 1 ? 'it' : 'them'}. Staff and the members of the project still see{' '}
                    {kept === 1 ? 'it' : 'them'}.
                </Text>
            )}
            {unchecked > 0 && (
                <Text>
                    {countOf(unchecked)} {unchecked === 1 ? 'is' : 'are'} not checked yet. Each one opens as soon as you
                    or an editor has checked it.
                </Text>
            )}
        </div>
    );
}
