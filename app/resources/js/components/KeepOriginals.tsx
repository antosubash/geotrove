import { Button, Heading, Modal, Switch, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { day } from '@/lib/day';
import { photos as countOf } from '@/lib/photos';

/** What an email has told the owner: how many originals go, and from when on. */
export interface OriginalsEnding {
    photos: number;
    from: string;
}

interface Props {
    datasetId: string;
    isKept: boolean;
    ending: OriginalsEnding | null;
}

/** Lets the owner of a collection decide what becomes of the originals once their photos are checked. */
export default function KeepOriginals({ datasetId, isKept, ending }: Props) {
    const [isSaving, setIsSaving] = useState(false);
    const [isAsking, setIsAsking] = useState(false);
    const store = (keep: boolean) =>
        router.patch(
            `/datasets/${datasetId}/originals`,
            { keep },
            {
                preserveScroll: true,
                onStart: () => setIsSaving(true),
                onSuccess: () => setIsAsking(false),
                onFinish: () => setIsSaving(false),
            },
        );

    return (
        <section id="originals" className="flex scroll-mt-4 flex-col gap-4">
            <Heading size="lg" level={2}>
                Originals
            </Heading>
            <Switch
                label="Keep the originals"
                description="Originals show every face and number plate. Unless you turn this on, each one is deleted for good 30 days after its photo was checked. You get an email a week before, and nothing is deleted without it. The covered copy always stays."
                checked={isKept}
                disabled={isSaving}
                onCheckedChange={(keep) => (keep ? store(true) : setIsAsking(true))}
            />
            {ending && !isKept && (
                <Text variant="strong">
                    From {day(ending.from)}, originals of {countOf(ending.photos)} are deleted, each 30 days after the
                    check. Turn this on if you want to keep them.
                </Text>
            )}
            <Modal
                open={isAsking}
                onOpenChange={setIsAsking}
                aria-label="Stop keeping the originals"
                className="w-full max-w-lg"
            >
                <div className="flex flex-col gap-6">
                    <div className="flex flex-col gap-2">
                        <Heading size="lg" level={2}>
                            Stop keeping the originals?
                        </Heading>
                        <Text>
                            Each one is deleted 30 days after its photo was checked. If that is over already, it is
                            deleted in about a week. You get an email a week before.{' '}
                            <strong>They do not come back</strong> if you turn this on again.
                        </Text>
                    </div>
                    <div className="flex flex-wrap justify-end gap-3">
                        <Modal.Close>
                            <Button variant="ghost">Cancel</Button>
                        </Modal.Close>
                        <Button variant="danger" loading={isSaving} onClick={() => store(false)}>
                            Stop keeping them
                        </Button>
                    </div>
                </div>
            </Modal>
        </section>
    );
}
