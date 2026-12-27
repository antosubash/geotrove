import { Callout, Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';

interface Props {
    datasets: { id: string; title: string; is_owner: boolean }[];
}

export default function Index({ datasets }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title="Datasets" />

            {status && <Callout variant="success" heading={status} className="mb-6" />}

            <Heading size="xl" level={1}>
                Datasets
            </Heading>

            {datasets.length === 0 ? (
                <Text className="mt-2">There are no datasets yet.</Text>
            ) : (
                <ul className="mt-6 flex flex-col gap-3">
                    {datasets.map((dataset) => (
                        <li key={dataset.id}>
                            <Link href={`/datasets/${dataset.id}`}>{dataset.title}</Link>
                            {!dataset.is_owner && <Text inline> shared with you</Text>}
                        </li>
                    ))}
                </ul>
            )}
        </AppLayout>
    );
}
