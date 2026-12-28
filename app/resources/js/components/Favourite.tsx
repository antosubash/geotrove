import { Button } from '@fluxui-dev/react';
import { StarIcon } from '@fluxui-dev/react/icons';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';

/** Marks a dataset, or takes the mark away. Nobody else learns of it. */
export default function Favourite({ datasetId, marked }: { datasetId: string; marked: boolean }) {
    const [isSaving, setIsSaving] = useState(false);

    return (
        <Button
            icon={StarIcon}
            iconVariant={marked ? 'solid' : 'outline'}
            aria-pressed={marked}
            disabled={isSaving}
            onClick={() =>
                router.visit(`/datasets/${datasetId}/favourite`, {
                    method: marked ? 'delete' : 'put',
                    preserveScroll: true,
                    preserveState: true,
                    onStart: () => setIsSaving(true),
                    onFinish: () => setIsSaving(false),
                })
            }
        >
            {t('Favourite')}
        </Button>
    );
}
