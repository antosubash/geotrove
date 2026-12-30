import { Button } from '@/components/ui';
import { StarIcon as UnmarkedIcon } from '@heroicons/react/24/outline';
import { StarIcon as MarkedIcon } from '@heroicons/react/16/solid';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';

/** Marks a dataset, or takes the mark away. Nobody else learns of it. */
export default function Favourite({ datasetId, marked }: { datasetId: string; marked: boolean }) {
    const [isSaving, setIsSaving] = useState(false);

    return (
        <Button
            icon={marked ? MarkedIcon : UnmarkedIcon}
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
