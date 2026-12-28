import { Button, Callout, Heading, Modal, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';
import { forgetVersion } from '@/lib/remembered-upload';
import { giveUpUpload, UploadStopped } from '@/lib/uploader';
import { CHANGES_WITH_A_VERSION } from '@/lib/version';

/** Removes an unfinished upload, also one that somebody else started or that cannot be continued any more. */
export default function GiveUpUpload({ versionId, name }: { versionId: string; name: string }) {
    const [isOpen, setIsOpen] = useState(false);
    const [isRemoving, setIsRemoving] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    const remove = async () => {
        setIsRemoving(true);
        setProblem(null);
        try {
            await giveUpUpload(versionId);
        } catch (error) {
            // One that has ended in the meantime is gone, as wanted, or it has finished, which the page then shows.
            if (!(error instanceof UploadStopped && error.reason === 'ended')) {
                setProblem(error instanceof UploadStopped ? error.message : t('Something went wrong in your browser.'));
                setIsRemoving(false);
                return;
            }
        }
        // Or choosing the same file again would try to continue it.
        forgetVersion(versionId);
        setIsOpen(false);
        setIsRemoving(false);
        router.reload({ only: CHANGES_WITH_A_VERSION });
    };

    return (
        <Modal
            open={isOpen}
            onOpenChange={setIsOpen}
            trigger={
                <Button size="sm" aria-label={t('Give up this upload of :name', { name })}>
                    {t('Give up this upload')}
                </Button>
            }
            aria-label={t('Give up this upload')}
            className="w-full max-w-lg"
        >
            <div className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2}>
                        {t('Give up this upload?')}
                    </Heading>
                    <Text className="wrap-anywhere">
                        {t(
                            'What has arrived of :name is removed. If someone is still sending it, their upload stops.',
                            {
                                name,
                            },
                        )}
                    </Text>
                </div>
                {problem && <Callout variant="danger" heading={problem} />}
                <div className="flex flex-wrap justify-end gap-3">
                    <Modal.Close>
                        <Button variant="ghost">{t('Cancel')}</Button>
                    </Modal.Close>
                    <Button variant="danger" disabled={isRemoving} onClick={() => void remove()}>
                        {t('Give it up')}
                    </Button>
                </div>
            </div>
        </Modal>
    );
}
