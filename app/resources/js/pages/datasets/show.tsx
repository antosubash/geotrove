import { Callout, Heading, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import UploadForm from '@/components/UploadForm';
import AppLayout from '@/layouts/AppLayout';
import type { UploadLimit } from '@/lib/uploader';

interface Props {
    dataset: { id: string; title: string; description: string; licence: string; owner: string };
    is_owner: boolean;
    upload_limit: UploadLimit;
}

export default function Show({ dataset, is_owner, upload_limit }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title={dataset.title} />

            {status && <Callout variant="success" heading={status} className="mb-6" />}

            <Heading size="xl" level={1}>
                {dataset.title}
            </Heading>
            <Text className="mt-2">
                {dataset.owner} · {dataset.licence}
            </Text>
            {dataset.description && <Text className="mt-6 whitespace-pre-line">{dataset.description}</Text>}
            {is_owner && <UploadForm datasetId={dataset.id} limit={upload_limit} />}
        </AppLayout>
    );
}
