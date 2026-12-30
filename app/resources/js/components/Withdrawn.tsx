import { Button, Callout, Text } from '@/components/ui';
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
                    ? t(
                          'Others can still open this page and read this, but they no longer get the file or what is shown of it.',
                      )
                    : t(
                          'The owner has taken back this file, so neither its download nor what was shown of it is available.',
                      )}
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
