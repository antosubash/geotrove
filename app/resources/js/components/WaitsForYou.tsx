import { Callout, Link, Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';

/** Tells a reviewer why they see this dataset, and where they decide. */
export default function WaitsForYou() {
    return (
        <Callout heading={t('This waits for your review')}>
            <Text>
                {t('Look at everything here before you decide whether everyone gets it.')}{' '}
                <Link href="/reviews">{t('Decide')}</Link>
            </Text>
        </Callout>
    );
}
