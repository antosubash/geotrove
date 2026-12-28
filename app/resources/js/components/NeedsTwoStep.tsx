import { Callout, Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';

/** Stands in place of a map whose requests are refused until two-step sign-in is set up. */
export default function NeedsTwoStep() {
    return (
        <Callout variant="warning" heading={t(NEEDS_TWO_STEP)}>
            <Text>{t('Open this page again to set it up.')}</Text>
        </Callout>
    );
}
