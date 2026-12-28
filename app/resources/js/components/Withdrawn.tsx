import { Button, Callout, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import { day } from '@/lib/day';
import { t } from '@/lib/i18n';

export interface Withdrawal {
    at: string;
    reason: string | null;
}

interface Props {
    withdrawal: Withdrawal;
    /** The number of the version. */
    number: number;
    /** Given to those who still get the file. */
    versionId?: string;
    canUndo: boolean;
}

/** Says that the version on the page was taken back. */
export default function Withdrawn({ withdrawal, number, versionId, canUndo }: Props) {
    return (
        <Callout
            variant="warning"
            heading={t('Version :number was withdrawn on :date', { number, date: day(withdrawal.at) })}
        >
            {withdrawal.reason && <Text className="whitespace-pre-line wrap-anywhere">{withdrawal.reason}</Text>}
            <Text>
                {versionId
                    ? t('Others can still open this page and read this, but they no longer get the map or the file.')
                    : t('The owner has taken back this file, so its map and download are not available.')}
            </Text>
            {versionId && canUndo && (
                <Form action={`/versions/${versionId}/withdraw`} method="delete" options={{ preserveScroll: true }}>
                    <Button type="submit" size="sm">
                        {t('Make available again')}
                    </Button>
                </Form>
            )}
        </Callout>
    );
}
