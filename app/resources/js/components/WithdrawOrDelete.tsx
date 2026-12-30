import { Button, Heading, Input, Modal, Text, Textarea } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';
import { useState } from 'react';
import { FoldHeading } from '@/components/Fold';
import { t } from '@/lib/i18n';

interface Props {
    dataset: { id: string; title: string };
    /** The version that can be withdrawn, if there is one. */
    versionId?: string;
    /** The number of that version. */
    number?: number;
    isCollection?: boolean;
}

/** Takes data back, for a while or for good. Only the owner is given this. */
export default function WithdrawOrDelete({ dataset, versionId, number, isCollection }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <FoldHeading size="lg">{versionId ? t('Withdraw or delete') : t('Delete')}</FoldHeading>
            <Text>
                {versionId && `${t('Withdraw this version if something is wrong with it. You can undo that.')} `}
                {isCollection
                    ? t('Deleting removes the collection for everyone and cannot be undone.')
                    : t('Deleting removes the dataset for everyone and cannot be undone.')}
            </Text>
            <div className="flex flex-wrap gap-3">
                {versionId && <Withdraw versionId={versionId} number={number} />}
                <Delete dataset={dataset} isCollection={isCollection} />
            </div>
        </section>
    );
}

function Withdraw({ versionId, number }: { versionId: string; number?: number }) {
    const [isOpen, setIsOpen] = useState(false);

    return (
        <Modal
            open={isOpen}
            onOpenChange={setIsOpen}
            trigger={<Button>{t('Withdraw version :number', { number: number ?? '' })}</Button>}
            aria-label={t('Withdraw version :number', { number: number ?? '' })}
            className="w-full max-w-lg"
        >
            <Form
                action={`/versions/${versionId}/withdraw`}
                method="post"
                options={{ preserveScroll: true }}
                onSuccess={() => setIsOpen(false)}
                className="flex flex-col gap-6"
            >
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2}>
                        {t('Withdraw version :number?', { number: number ?? '' })}
                    </Heading>
                    <Text>
                        {t(
                            'People you share the dataset with lose the map and the download of this version at once. They see that it was withdrawn, when, and your reason. You keep both, and can make them available again.',
                        )}
                    </Text>
                </div>
                <Textarea
                    name="reason"
                    label={t('Reason')}
                    badge={t('Optional')}
                    description={t('Everyone who can see the dataset reads this.')}
                    maxLength={1000}
                    rows={3}
                />
                <Buttons>
                    <Button type="submit" variant="primary">
                        {t('Withdraw')}
                    </Button>
                </Buttons>
            </Form>
        </Modal>
    );
}

function Delete({ dataset, isCollection }: Pick<Props, 'dataset' | 'isCollection'>) {
    const open = isCollection ? t('Delete the collection') : t('Delete the dataset');

    return (
        <Modal trigger={<Button variant="danger">{open}</Button>} aria-label={open} className="w-full max-w-lg">
            <Form action={`/datasets/${dataset.id}`} method="delete" className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2} className="wrap-anywhere">
                        {t('Delete “:title”?', { title: dataset.title })}
                    </Heading>
                    <Text>
                        {t(
                            'This removes its page, its map and every file you uploaded to it, for you and everyone else.',
                        )}{' '}
                        <strong>{t('It cannot be undone.')}</strong>{' '}
                        {t(
                            'Copies that people have downloaded stay with them, and backups of the server may keep one.',
                        )}
                    </Text>
                </div>
                <Input
                    name="confirmation"
                    label={t('Type delete to confirm')}
                    autoComplete="off"
                    autoCapitalize="none"
                    required
                />
                <Buttons>
                    <Button type="submit" variant="danger">
                        {t('Delete for good')}
                    </Button>
                </Buttons>
            </Form>
        </Modal>
    );
}

function Buttons({ children }: { children: React.ReactNode }) {
    return (
        <div className="flex flex-wrap justify-end gap-3">
            <Modal.Close>
                <Button variant="ghost">{t('Cancel')}</Button>
            </Modal.Close>
            {children}
        </div>
    );
}
