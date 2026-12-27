import { Button, Callout, Card, Heading, Text } from '@fluxui-dev/react';
import { PlusIcon } from '@fluxui-dev/react/icons';
import { Head, Link, usePage } from '@inertiajs/react';

import StorageUse, { type Storage } from '@/components/StorageUse';
import AppLayout from '@/layouts/AppLayout';

interface Props {
    datasets: { id: string; title: string; owner: string; is_owner: boolean }[];
    storage: Storage;
}

export default function Index({ datasets, storage }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title="Datasets" />

            <div className="max-w-3xl">
                {status && <Callout variant="success" heading={status} className="mb-6" />}

                <div className="flex flex-wrap items-center justify-between gap-4">
                    <Heading size="xl" level={1}>
                        Datasets
                    </Heading>
                    <Button href="/datasets/create" variant="primary" icon={PlusIcon}>
                        New dataset
                    </Button>
                </div>

                <Text className="mt-2">
                    <StorageUse storage={storage} />
                </Text>

                {datasets.length === 0 ? (
                    <Text className="mt-4">
                        There are no datasets yet. Create one, or ask a colleague to share theirs with you.
                    </Text>
                ) : (
                    <ul className="mt-6 flex flex-col gap-3">
                        {datasets.map((dataset) => (
                            <li key={dataset.id}>
                                <Link href={`/datasets/${dataset.id}`} className="block">
                                    <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                        <Heading className="wrap-anywhere">{dataset.title}</Heading>
                                        <Text className="wrap-anywhere">
                                            {dataset.is_owner ? 'Yours' : `Shared with you by ${dataset.owner}`}
                                        </Text>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
            </div>
        </AppLayout>
    );
}
