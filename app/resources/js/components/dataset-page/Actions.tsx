import { Button } from '@fluxui-dev/react';
import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import ContactOwner from '@/components/ContactOwner';
import CopyLink from '@/components/CopyLink';
import Favourite from '@/components/Favourite';
import type { Dataset, Viewer } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

export default function Actions({ dataset, viewer }: { dataset: Dataset; viewer: Viewer }) {
    const { url } = usePage();
    const [starting, setStarting] = useState(false);
    const useInMap = () => {
        setStarting(true);
        router.post(
            '/presentations',
            { kind: 'map', title: dataset.title, dataset: dataset.id },
            { onFinish: () => setStarting(false) },
        );
    };

    return (
        <div className="flex flex-wrap gap-3">
            {viewer.can_edit && <Button href={`/datasets/${dataset.id}/edit`}>{t('Edit details')}</Button>}
            {viewer.can_map && (
                <Button disabled={starting} onClick={useInMap}>
                    {t('Use in a map')}
                </Button>
            )}
            {viewer.is_favourite !== null && <Favourite datasetId={dataset.id} marked={viewer.is_favourite} />}
            {viewer.can_contact && <ContactOwner datasetId={dataset.id} owner={dataset.owner} />}
            {/* Last, so that what it says after copying moves nothing. */}
            <CopyLink path={url.split('?')[0]!} />
        </div>
    );
}
