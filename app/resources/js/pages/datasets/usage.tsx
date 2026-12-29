import { Button, Heading, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import UsageMonths from '@/components/UsageMonths';
import AppLayout from '@/layouts/AppLayout';
import { t } from '@/lib/i18n';
import type { Month } from '@/lib/usage';

interface Props {
    dataset: { id: string; title: string; is_collection: boolean };
    months: Month[];
}

export default function Usage({ dataset, months }: Props) {
    return (
        <AppLayout>
            <Head title={t('Usage of :title', { title: dataset.title })} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Usage')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
                </div>

                <Text>
                    {t(
                        'Counted each night from the access log, for the days before. A visit counts as one opening an hour for each person, version and way in. A download counts once a day for each person and version. Your own use and search engines are not counted.',
                    )}
                </Text>

                <UsageMonths months={months} />

                <div>
                    <Button href={`/datasets/${dataset.id}`} variant="ghost">
                        {dataset.is_collection ? t('Back to the collection') : t('Back to the dataset')}
                    </Button>
                </div>
            </div>
        </AppLayout>
    );
}
