import { Heading, Switch } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

/** Lets the owner decide whether AI assistants may read the dataset. */
export default function AssistantAccess({ datasetId, open }: { datasetId: string; open: boolean }) {
    const [isSaving, setIsSaving] = useState(false);

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                AI assistants
            </Heading>
            <Switch
                label="AI assistants may read this"
                description="For you and the people you share it with. What an assistant reads goes to the company that runs it. Assistants can always read a public dataset."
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
