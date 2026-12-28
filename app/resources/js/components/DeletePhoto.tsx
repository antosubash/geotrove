import { Button, Heading, Modal, Text } from '@fluxui-dev/react';
import { TrashIcon } from '@fluxui-dev/react/icons';
import { useRef, useState } from 'react';

import { t } from '@/lib/i18n';
import { decide } from '@/lib/checking';

interface Props {
    name: string;
    /** Deletes it. What it throws is shown, and the question stays open. */
    onDelete: () => Promise<void>;
    /** Gets the focus afterwards, because the button is gone with the photo. */
    focusAfter: () => HTMLElement | null | undefined;
}

/** Asks before a photo is deleted for good. Only the owner is given this. */
export default function DeletePhoto({ name, onDelete, focusAfter }: Props) {
    const [isOpen, setIsOpen] = useState(false);
    const [isDeleting, setIsDeleting] = useState(false);
    const [problem, setProblem] = useState('');
    const isDeleted = useRef(false);
    const confirm = async () => {
        setIsDeleting(true);
        setProblem('');
        try {
            await onDelete();
            isDeleted.current = true;
            setIsOpen(false);
        } catch (error) {
            setProblem(error instanceof Error ? error.message : t('It could not be deleted.'));
        }
        setIsDeleting(false);
    };

    return (
        <Modal
            open={isOpen}
            onOpenChange={(open) => {
                // Closing it would look as if that stopped the deletion.
                if (isDeleting) return;
                setIsOpen(open);
                setProblem('');
            }}
            trigger={
                <Button size="sm" variant="ghost" icon={TrashIcon} aria-label={t('Delete :name', { name })}>
                    {t('Delete')}
                </Button>
            }
            finalFocus={() => {
                const next = isDeleted.current ? focusAfter() : null;
                // By itself, the dialog would go to the first button in there, which can belong to the deleted photo.
                next?.focus({ preventScroll: true });
                return !next;
            }}
            aria-label={t('Delete the photo')}
            className="w-full max-w-lg"
        >
            <div className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2} className="wrap-anywhere">
                        {t('Delete “:name”?', { name })}
                    </Heading>
                    <Text>
                        {t('This removes the photo with its original, for you and everyone else.')}{' '}
                        <strong>{t('It cannot be undone.')}</strong>{' '}
                        {t('To only hide it from others, withhold it instead. Backups of the server may keep a copy.')}
                    </Text>
                    {problem && <Text role="alert">{problem}</Text>}
                </div>
                <div className="flex flex-wrap justify-end gap-3">
                    <Modal.Close>
                        <Button variant="ghost" disabled={isDeleting}>
                            {t('Cancel')}
                        </Button>
                    </Modal.Close>
                    <Button variant="danger" loading={isDeleting} onClick={() => void confirm()}>
                        {t('Delete for good')}
                    </Button>
                </div>
            </div>
        </Modal>
    );
}

/** For a page that shows the photo on its own: waits until it is deleted. */
export const deleteNow = (photo: { id: string; run?: string | null }) =>
    decide({ id: photo.id, run: photo.run ?? '' }, 'delete');
