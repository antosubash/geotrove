import { Button } from '@fluxui-dev/react';
import { MapIcon } from '@fluxui-dev/react/icons';
import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import ContactOwner from '@/components/ContactOwner';
import CopyLink from '@/components/CopyLink';
import Favourite from '@/components/Favourite';
import type { Dataset, VersionFile, Viewer } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

interface Props {
    dataset: Dataset;
    viewer: Viewer;
    file: VersionFile;
}

export default function Actions({ dataset, viewer, file: { ready, map } }: Props) {
    const { url } = usePage();

    return (
        <div className="flex flex-wrap gap-3">
            {ready?.has_table && <Button href={`/versions/${ready.id}/rows`}>{t('Look at the table')}</Button>}
            {map && viewer.can_edit && (
                <Button href={`/versions/${map.version_id}/style`}>{t('Edit map style')}</Button>
            )}
            {viewer.can_edit && <Button href={`/datasets/${dataset.id}/edit`}>{t('Edit details')}</Button>}
            {viewer.is_favourite !== null && <Favourite datasetId={dataset.id} marked={viewer.is_favourite} />}
            {viewer.can_contact && <ContactOwner datasetId={dataset.id} owner={dataset.owner} />}
            {/* Last, so that what it says after copying moves nothing. */}
            <CopyLink path={url.split('?')[0]!} />
        </div>
    );
}

/** Starts a map with the dataset. */
export function UseInMap({ dataset }: { dataset: Dataset }) {
    const [starting, setStarting] = useState(false);

    return (
        <Button
            icon={MapIcon}
            disabled={starting}
            onClick={() => {
                setStarting(true);
                router.post(
                    '/presentations',
                    { kind: 'map', title: dataset.title, dataset: dataset.id },
                    { onFinish: () => setStarting(false) },
                );
            }}
        >
            {t('Use in a map')}
        </Button>
    );
}
