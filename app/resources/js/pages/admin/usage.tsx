import { Text } from '@fluxui-dev/react';

import UsageMonths from '@/components/UsageMonths';
import AdminLayout from '@/layouts/AdminLayout';
import { t } from '@/lib/i18n';
import type { Month } from '@/lib/usage';

export default function Usage({ months }: { months: Month[] }) {
    return (
        <AdminLayout title={t('Usage')}>
            <div className="flex max-w-3xl flex-col gap-6">
                <Text>
                    {t(
                        'All datasets and collections together, counted each night from their access logs. What owners did themselves, search engines and administrators who opened a dataset for an hour are not counted.',
                    )}
                </Text>
                <UsageMonths months={months} />
            </div>
        </AdminLayout>
    );
}
