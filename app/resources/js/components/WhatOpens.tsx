import { Heading, Text } from '@fluxui-dev/react';

import Plain from './Plain';

export interface Opening {
    /** Why the dataset cannot be made public now. */
    blocked: string | null;
    versions: {
        id: string;
        number: number;
        name: string;
        size: string;
        /** Not open now, but as soon as the owner makes it available again. */
        withdrawn: boolean;
        layers: { name: string; columns: string[] }[];
        attachments: { name: string; size: string }[];
    }[];
}

interface Props extends Pick<Opening, 'versions'> {
    /** Who gets it. */
    to?: 'everyone' | 'them';
}

/** Everything that others get once the dataset is open to them. */
export default function WhatOpens({ versions, to = 'everyone' }: Props) {
    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{to === 'everyone' ? 'What everyone will see' : 'The files that they will see'}</Heading>
            <Text>
                {to === 'everyone'
                    ? 'The title, the description and all other details, your name, and the map.'
                    : 'And your name and the map.'}
            </Text>
            {versions.length === 0 && <Text>There is no file yet.</Text>}
            {versions.map((version) => (
                <div key={version.id} className="flex flex-col gap-2">
                    <Text variant="strong" className="wrap-anywhere">
                        Version {version.number}: <Plain>{version.name}</Plain> ({version.size})
                    </Text>
                    {version.withdrawn && <Text>Withdrawn. It opens if you make it available again.</Text>}
                    {version.layers.map((layer) => (
                        <Text key={layer.name} className="wrap-anywhere">
                            Columns of “<Plain>{layer.name}</Plain>”:{' '}
                            <Plain>{layer.columns.join(', ') || 'none'}</Plain>
                        </Text>
                    ))}
                    {version.attachments.map((attachment) => (
                        <Text key={attachment.name} className="wrap-anywhere">
                            Attached: <Plain>{attachment.name}</Plain> ({attachment.size})
                        </Text>
                    ))}
                </div>
            ))}
            <Text>
                The download is the file as you uploaded it. It holds everything that was in it, also layers, tables and
                notes that the map and this list leave out. A file that you add later opens as soon as it is ready.
            </Text>
        </div>
    );
}
