import { Link, Text } from '@fluxui-dev/react';

import DatasetMap from '@/components/DatasetMap';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';

export interface EmbedPage {
    title: string;
    link: string;
    map: MapVersion | null;
    withdrawn: boolean;
}

/** The map, its legend and time slider, and a way to the dataset. */
export default function Embed({ title, link, map, withdrawn }: EmbedPage) {
    return (
        <main className="flex min-h-dvh flex-col gap-2 p-2">
            <h1 className="font-medium wrap-anywhere">
                <Link href={link} target="_blank" rel="noopener">
                    {title}
                </Link>
            </h1>
            {map ? (
                <DatasetMap version={map} embedded />
            ) : (
                <Text>{withdrawn ? t('This file has been withdrawn.') : t('There is no map to show yet.')}</Text>
            )}
        </main>
    );
}
