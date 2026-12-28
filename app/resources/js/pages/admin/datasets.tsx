import { Button, Heading, Input, Separator, Text, Textarea } from '@fluxui-dev/react';
import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import { msg, t } from '@/lib/i18n';
import AdminLayout from '@/layouts/AdminLayout';
import { datasetId } from '@/lib/dataset-address';

/** The same in every language. */
const SHAPE_OF_ADDRESS = 'https://…/datasets/…';
const NOT_AN_ADDRESS = msg('This is not the address of a dataset.');

export default function Datasets() {
    return (
        <AdminLayout title={t('Datasets')}>
            <Text className="mb-8 max-w-2xl">
                {t(
                    'You cannot look up private datasets here. Ask for the address of the dataset, which its owner and the people it is shared with can copy from their browser.',
                )}
            </Text>
            <div className="flex max-w-xl flex-col gap-10">
                <Open />
                <Separator />
                <NewOwner />
            </div>
        </AdminLayout>
    );
}

function Open() {
    const { errors } = usePage().props;
    const [address, setAddress] = useState('');
    const [reason, setReason] = useState('');
    const [unread, setUnread] = useState(false);
    const [sending, setSending] = useState(false);

    function send() {
        const id = datasetId(address);
        setUnread(id === null);
        if (id === null) return;

        router.post(
            `/admin/datasets/${id}/openings`,
            { reason },
            { preserveScroll: 'errors', onStart: () => setSending(true), onFinish: () => setSending(false) },
        );
    }

    return (
        <form
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
            className="flex flex-col gap-4"
        >
            <div>
                <Heading size="lg" level={2}>
                    {t('Open a dataset for one hour')}
                </Heading>
                <Text className="mt-2">
                    {t(
                        'You can then look at it and download it, but not change it. Its owner gets an email with your name, address and reason, and sees in the access log what you open and download. Collections of photos cannot be opened.',
                    )}
                </Text>
            </div>
            <Input
                label={t('Address of the dataset')}
                placeholder={SHAPE_OF_ADDRESS}
                value={address}
                onChange={(event) => setAddress(event.target.value)}
                error={unread ? t(NOT_AN_ADDRESS) : errors.opening}
                required
            />
            <Textarea
                label={t('Reason')}
                description={t('The owner of the dataset reads this.')}
                value={reason}
                onChange={(event) => setReason(event.target.value)}
                error={errors.reason}
                maxLength={500}
                rows={3}
                required
            />
            <Button type="submit" variant="primary" disabled={sending} className="self-start">
                {t('Open for one hour')}
            </Button>
        </form>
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
            className="flex flex-col gap-4"
        >
            <div>
                <Heading size="lg" level={2}>
                    {t('Give a dataset to a new owner')}
                </Heading>
                <Text className="mt-2">
                    {t(
                        'For example when someone leaves. The old owner cannot change the dataset any more, and opens it only if it is open to them in another way. Everyone else who can open it still can. Both owners get an email with your name.',
                    )}
                </Text>
            </div>
            <Input
                label={t('Address of the dataset')}
                placeholder={SHAPE_OF_ADDRESS}
                value={address}
                onChange={(event) => setAddress(event.target.value)}
                error={unread ? t(NOT_AN_ADDRESS) : errors.dataset}
                required
            />
            <Input
                type="email"
                label={t('Email address of the new owner')}
                description={t('They need an account. You cannot take a dataset yourself.')}
                value={email}
                onChange={(event) => setEmail(event.target.value)}
                error={errors.email}
                maxLength={255}
                required
            />
            <Button type="submit" variant="primary" disabled={sending} className="self-start">
                {t('Give to the new owner')}
            </Button>
        </form>
    );
}
