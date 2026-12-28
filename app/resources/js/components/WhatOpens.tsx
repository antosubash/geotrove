import { Heading, Text } from '@fluxui-dev/react';

export interface Opening {
    /** Why the dataset cannot be opened that far now. */
    blocked: string | null;
    versions: OpenVersion[];
}

export interface OpenVersion {
    id: string;
    number: number;
    name: string;
    size: string;
    change_note: string | null;
    /** Not open now, but as soon as the owner makes it available again. */
    withdrawn: boolean;
    /** It is not known what is in the file. */
    unread: boolean;
    layers: { name: string; columns: string[] }[];
    attachments: { name: string; size: string }[];
}

interface Props extends Pick<Opening, 'versions'> {
    /** Who gets it. */
    to: 'everyone' | 'staff';
}

/** Everything that others get once the dataset is open to them. */
export default function WhatOpens({ versions, to }: Props) {
    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{to === 'everyone' ? 'What everyone will see' : 'What all staff will see'}</Heading>
            <Text>The title, the description and all other details, your name, and the map.</Text>
            {versions.map((version) => (
                <div key={version.id} className="flex flex-col gap-2">
                    <Text variant="strong" className="wrap-anywhere">
                        Version {version.number}: {version.name} ({version.size})
                    </Text>
                    {version.withdrawn && <Text>Withdrawn. It opens if you make it available again.</Text>}
                    {version.change_note && (
                        <Text className="whitespace-pre-line wrap-anywhere">
                            What has changed: {version.change_note}
                        </Text>
                    )}
                    <Contents version={version} />
                </div>
            ))}
            <Text>
                The download is the file as it was uploaded. {WHOLE_FILE} A file that is added later opens once you or
                an editor releases it.
            </Text>
        </div>
    );
}

export const WHOLE_FILE =
    'It holds everything that was in it, also layers, tables and notes that the map and this list leave out.';

/** The columns and attachments that others get with a version. */
export function Contents({ version }: { version: OpenVersion }) {
    return (
        <>
            {version.layers.map((layer) => (
                <Text key={layer.name} className="wrap-anywhere">
                    Columns of “{layer.name}”: {layer.columns.join(', ') || 'none'}
                </Text>
            ))}
            {version.attachments.map((attachment) => (
                <Text key={attachment.name} className="wrap-anywhere">
                    Attached: {attachment.name} ({attachment.size})
                </Text>
            ))}
        </>
    );
}
