import { Button, Heading, Input, Text } from '@fluxui-dev/react';
import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import AdminLayout from '@/layouts/AdminLayout';
import { datasetId } from '@/lib/dataset-address';

export default function Datasets() {
    return (
        <AdminLayout title="Datasets">
            <Text className="mb-8 max-w-2xl">
                You cannot look up private datasets here. Ask for the address of the dataset, which its owner and the
                people it is shared with can copy from their browser.
            </Text>
            <NewOwner />
        </AdminLayout>
    );
}

function NewOwner() {
    const { errors } = usePage().props;
    const [address, setAddress] = useState('');
    const [email, setEmail] = useState('');
    const [unread, setUnread] = useState(false);
    const [sending, setSending] = useState(false);

    function send() {
        const id = datasetId(address);
        setUnread(id === null);
        if (id === null) return;

        router.patch(
            `/admin/datasets/${id}/owner`,
            { email },
            {
                preserveScroll: true,
                onStart: () => setSending(true),
                onSuccess: () => {
                    setAddress('');
                    setEmail('');
                },
                onFinish: () => setSending(false),
            },
        );
    }

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
            className="flex max-w-xl flex-col gap-4"
        >
            <div>
                <Heading size="lg" level={2}>
                    Give a dataset to a new owner
                </Heading>
                <Text className="mt-2">
                    For example when someone leaves. The old owner cannot change the dataset any more, and opens it only
                    if it is open to them in another way. Everyone else who can open it still can. Both owners get an
                    email with your name.
                </Text>
            </div>
            <Input
                label="Address of the dataset"
                placeholder="https://…/datasets/…"
                value={address}
                onChange={(event) => setAddress(event.target.value)}
                error={unread ? 'This is not the address of a dataset.' : errors.dataset}
                required
            />
            <Input
                type="email"
                label="Email address of the new owner"
                description="They need an account. You cannot take a dataset yourself."
                value={email}
                onChange={(event) => setEmail(event.target.value)}
                error={errors.email}
                maxLength={255}
                required
            />
            <Button type="submit" variant="primary" disabled={sending} className="self-start">
                Give to the new owner
            </Button>
        </form>
    );
}
