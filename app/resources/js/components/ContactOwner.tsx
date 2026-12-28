import { Button, Heading, Modal, Text, Textarea } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';
import { useState } from 'react';

import Status from '@/components/Status';

/** Writes to the owner of a dataset, whose address the writer does not learn. */
export default function ContactOwner({ datasetId, owner }: { datasetId: string; owner: string }) {
    const [isOpen, setIsOpen] = useState(false);
    const [isSent, setIsSent] = useState(false);

    return (
        <Modal
            open={isOpen}
            onOpenChange={(open) => {
                setIsOpen(open);
                if (open) setIsSent(false);
            }}
            trigger={<Button>Contact the owner</Button>}
            aria-label="Contact the owner"
            className="w-full max-w-lg"
        >
            {isSent ? (
                <div className="flex flex-col gap-6">
                    <Status message="Your message is on its way." />
                    <Modal.Close>
                        <Button className="self-end">Close</Button>
                    </Modal.Close>
                </div>
            ) : (
                <Form
                    action={`/datasets/${datasetId}/messages`}
                    method="post"
                    options={{ preserveScroll: true, preserveState: true }}
                    onSuccess={() => setIsSent(true)}
                    className="flex flex-col gap-6"
                >
                    {({ errors, processing }) => (
                        <>
                            <div className="flex flex-col gap-2">
                                <Heading size="lg" level={2}>
                                    Write to {owner}
                                </Heading>
                                <Text>
                                    They get your message by email, with your name and your email address, so that they
                                    can answer you. You do not see theirs unless they answer.
                                </Text>
                            </div>
                            <Textarea
                                name="message"
                                label="Message"
                                rows={5}
                                maxLength={2000}
                                required
                                error={errors.message}
                            />
                            <div className="flex flex-wrap justify-end gap-3">
                                <Modal.Close>
                                    <Button variant="ghost">Cancel</Button>
                                </Modal.Close>
                                <Button type="submit" variant="primary" disabled={processing}>
                                    Send
                                </Button>
                            </div>
                        </>
                    )}
                </Form>
            )}
        </Modal>
    );
}
