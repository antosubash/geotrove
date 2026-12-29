import { Button } from '@fluxui-dev/react';
import { usePage } from '@inertiajs/react';

import ContactOwner from '@/components/ContactOwner';
import CopyLink from '@/components/CopyLink';
import Favourite from '@/components/Favourite';
import type { Dataset, Viewer } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

export default function Actions({ dataset, viewer }: { dataset: Dataset; viewer: Viewer }) {
    const { url } = usePage();

    return (
        <div className="flex flex-wrap gap-3">
            {viewer.can_edit && <Button href={`/datasets/${dataset.id}/edit`}>{t('Edit details')}</Button>}
            {viewer.is_favourite !== null && <Favourite datasetId={dataset.id} marked={viewer.is_favourite} />}
            {viewer.can_contact && <ContactOwner datasetId={dataset.id} owner={dataset.owner} />}
            {/* Last, so that what it says after copying moves nothing. */}
            <CopyLink path={url.split('?')[0]!} />
        </div>
    );
}
