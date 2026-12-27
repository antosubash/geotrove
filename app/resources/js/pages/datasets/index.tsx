import { Callout, Heading, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';

export default function Index() {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title="Datasets" />

            {status && <Callout variant="success" heading={status} className="mb-6" />}

            <Heading size="xl" level={1}>
                Datasets
            </Heading>
            <Text className="mt-2">There are no datasets yet.</Text>
        </AppLayout>
    );
}
