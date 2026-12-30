import { Heading, Text } from '@/components/ui';

import Plain from './Plain';
import { msg, rich, t, tc } from '@/lib/i18n';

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
    /** Others also get a map of it. */
    has_map: boolean;
    layers: { name: string; columns: string[] }[];
    /** Of a NetCDF file, also those that no map shows. */
    variables: string[];
    attachments: { name: string; size: string }[];
}

interface Props extends Pick<Opening, 'versions'> {
    /** Who gets it. */
    to: 'everyone' | 'staff' | 'them';
}

const headings: Record<Props['to'], string> = {
    everyone: msg('What everyone will see'),
    staff: msg('What all staff will see'),
    them: msg('The files that they will see'),
};

/** Everything that others get once the dataset is open to them. */
export default function WhatOpens({ versions, to }: Props) {
    // Without a file yet, the first one opens by itself, and most have a map.
    const hasMap = versions.length === 0 || versions.some((version) => version.has_map);

    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{t(headings[to])}</Heading>
            <Text>
                {to === 'them'
                    ? hasMap
                        ? t('And your name and the map.')
                        : t('And your name.')
                    : hasMap
                      ? t('The title, the description and all other details, your name, and the map.')
                      : t('The title, the description and all other details, and your name.')}
            </Text>
            {versions.map((version) => (
                <VersionThatOpens
                    key={version.id}
                    version={version}
                    withdrawn={t('Withdrawn. It opens if you make it available again.')}
                />
            ))}
            {versions.length > 0 ? (
                <Text>
                    {t('The download is the file as it was uploaded.')} {t(WHOLE_FILE)}{' '}
                    {t('A file that is added later opens once you or an editor releases it.')}
                </Text>
            ) : (
                <Text>
                    {t(
                        'There is no file yet that others could see. The first one that you or an editor uploads opens as soon as it is ready. One from an AI assistant waits until you release it.',
                    )}
                </Text>
            )}
        </div>
    );
}

/** One of the versions. What to say about a withdrawn one depends on who reads it. */
export function VersionThatOpens({ version, withdrawn }: { version: OpenVersion; withdrawn: string }) {
    return (
        <div className="flex flex-col gap-2">
            <Text variant="strong" className="wrap-anywhere">
                {rich('Version :number: :name (:size)', {
                    number: version.number,
                    name: <Plain>{version.name}</Plain>,
                    size: version.size,
                })}
            </Text>
            {version.withdrawn && <Text>{withdrawn}</Text>}
            {version.unread && <Text>{t('It is not known which columns the file has.')}</Text>}
            {version.change_note && (
                <Text className="wrap-anywhere">
                    {rich('What has changed: :note', { note: <Plain>{version.change_note}</Plain> })}
                </Text>
            )}
            <Contents version={version} />
        </div>
    );
}

export const WHOLE_FILE = msg(
    'It holds everything that was in it, also layers, tables and notes that the map and this list leave out.',
);

/** Where the file comes from, and the columns and attachments that others get with a version. */
export function Contents({ version }: { version: OpenVersion }) {
    return (
        <>
            {version.from_assistant && (
                <Text variant="strong">
                    {t('An AI assistant sent this file or a part of it. Check that it holds only what others may see.')}
                </Text>
            )}
            {version.layers.map((layer) => (
                <Text key={layer.name} className="wrap-anywhere">
                    {rich('Columns of “:layer”: :columns', {
                        layer: <Plain>{layer.name}</Plain>,
                        columns: <Plain>{layer.columns.join(', ') || t('none')}</Plain>,
                    })}
                </Text>
            ))}
            {version.variables.length > 0 && (
                <Text className="wrap-anywhere">
                    {rich('Variables: :variables', { variables: <Plain>{version.variables.join(', ')}</Plain> })}
                </Text>
            )}
            {version.attachments.map((attachment) => (
                <Text key={attachment.name} className="wrap-anywhere">
                    {rich('Attached: :name (:size)', {
                        name: <Plain>{attachment.name}</Plain>,
                        size: attachment.size,
                    })}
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
    const heading = {
        everyone: tc(open, 'Everyone will see :count photo', 'Everyone will see :count photos'),
        staff: tc(open, 'All staff will see :count photo', 'All staff will see :count photos'),
        members: tc(
            open,
            'The members of the project will see :count photo',
            'The members of the project will see :count photos',
        ),
    }[to];

    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{heading}</Heading>
            <Text>
                {t(
                    'And the title, the description and all other details, your name, and where the photos were taken. Nobody else gets an original or the name of a file.',
                )}
            </Text>
            {to === 'everyone' && (
                <Text>
                    {t(
                        'Those with a place are also in a public list, so that maps and websites elsewhere can show them, with the authors that you name or else your name. If you close the collection, they are gone from the list, but others may have kept copies.',
                    )}
                </Text>
            )}
            {kept > 0 && (
                <Text>
                    {tc(
                        kept,
                        ':count photo stays closed to them, because the licence does not let everyone use it. Staff and the members of the project still see it.',
                        ':count photos stay closed to them, because the licence does not let everyone use them. Staff and the members of the project still see them.',
                    )}
                </Text>
            )}
            {unchecked > 0 && (
                <Text>
                    {tc(
                        unchecked,
                        ':count photo is not checked yet. It opens as soon as you or an editor has checked it.',
                        ':count photos are not checked yet. Each one opens as soon as you or an editor has checked it.',
                    )}
                </Text>
            )}
        </div>
    );
}
