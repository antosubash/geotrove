import { Callout, Heading, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';

interface Props {
    dataset: { id: string; title: string; description: string; licence: string; owner: string };
}

export default function Show({ dataset }: Props) {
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
        </AppLayout>
    );
}
