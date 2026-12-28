import { Button, Heading, Input, Modal, Text, Textarea } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';
import { useState } from 'react';

interface Props {
    dataset: { id: string; title: string };
    /** The version that can be withdrawn, if there is one. */
    versionId?: string;
    /** The number of that version. */
    number?: number;
}

/** Takes data back, for a while or for good. Only the owner is given this. */
export default function WithdrawOrDelete({ dataset, versionId, number }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                {versionId ? 'Withdraw or delete' : 'Delete'}
            </Heading>
            <Text>
                {versionId && 'Withdraw this version if something is wrong with it. You can undo that. '}
                Deleting removes the dataset for everyone and cannot be undone.
            </Text>
            <div className="flex flex-wrap gap-3">
                {versionId && <Withdraw versionId={versionId} number={number} />}
                <Delete dataset={dataset} />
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
            trigger={<Button>Withdraw version {number}</Button>}
            aria-label={`Withdraw version ${number}`}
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
                        Withdraw version {number}?
                    </Heading>
                    <Text>
                        People you share the dataset with lose the map and the download of this version at once. They
                        see that it was withdrawn, when, and your reason. You keep both, and can make them available
                        again.
                    </Text>
                </div>
                <Textarea
                    name="reason"
                    label="Reason"
                    badge="Optional"
                    description="Everyone who can see the dataset reads this."
                    maxLength={1000}
                    rows={3}
                />
                <Buttons>
                    <Button type="submit" variant="primary">
                        Withdraw
                    </Button>
                </Buttons>
            </Form>
        </Modal>
    );
}

function Delete({ dataset }: Pick<Props, 'dataset'>) {
    return (
        <Modal
            trigger={<Button variant="danger">Delete the dataset</Button>}
            aria-label="Delete the dataset"
            className="w-full max-w-lg"
        >
            <Form action={`/datasets/${dataset.id}`} method="delete" className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2}>
                        Delete the dataset?
                    </Heading>
                    <Text>
                        This removes its page, its map and every file you uploaded to it, for you and everyone else.{' '}
                        <strong>It cannot be undone.</strong> Copies that people have downloaded stay with them, and
                        backups of the server may keep one.
                    </Text>
                </div>
                <Input
                    name="title"
                    label="Type the title to confirm"
                    description={<span className="wrap-anywhere">{dataset.title}</span>}
                    autoComplete="off"
                    required
                />
                <Buttons>
                    <Button type="submit" variant="danger">
                        Delete for good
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
                <Button variant="ghost">Cancel</Button>
            </Modal.Close>
            {children}
        </div>
    );
}
