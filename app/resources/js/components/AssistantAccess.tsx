import { Switch } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { FoldHeading } from '@/components/Fold';
import { t } from '@/lib/i18n';

/** Lets the owner decide whether AI assistants may read the dataset. */
export default function AssistantAccess({ datasetId, open }: { datasetId: string; open: boolean }) {
    const [isSaving, setIsSaving] = useState(false);

    return (
        <section className="flex flex-col gap-4">
            <FoldHeading size="lg">{t('AI assistants')}</FoldHeading>
            <Switch
                label={t('AI assistants may read this')}
                description={t(
                    'For you and everyone else who can see it. What an assistant reads goes to the company that runs it. Assistants can always read a public dataset.',
                )}
                checked={open}
                disabled={isSaving}
                onCheckedChange={(next) =>
                    router.put(
                        `/datasets/${datasetId}/assistants`,
                        { open: next },
                        {
                            preserveScroll: true,
                            onStart: () => setIsSaving(true),
                            onFinish: () => setIsSaving(false),
                        },
                    )
                }
            />
        </section>
    );
}
