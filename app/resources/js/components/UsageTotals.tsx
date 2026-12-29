import { Link, Text } from '@fluxui-dev/react';

import { formats, t } from '@/lib/i18n';
import type { Totals } from '@/lib/usage';

/** How often the dataset was opened and downloaded, with the way to each month for its owner. */
export default function UsageTotals({ datasetId, usage }: { datasetId: string; usage: Totals }) {
    if (!usage) return null;

    return (
        <Text>
            {t('Opened: :opens. Downloaded: :downloads. Counted each night.', {
                opens: usage.opens.toLocaleString(formats()),
                downloads: usage.downloads.toLocaleString(formats()),
            })}
            {usage.by_month && (
                <>
                    {' '}
                    <Link href={`/datasets/${datasetId}/usage`}>{t('See each month')}</Link>
                </>
            )}
        </Text>
    );
}
