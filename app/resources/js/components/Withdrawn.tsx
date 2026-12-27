import { Button, Callout, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import { day } from '@/lib/day';

export interface Withdrawal {
    at: string;
    reason: string | null;
}

interface Props {
    withdrawal: Withdrawal;
    /** Given to those who still get the file. */
    versionId?: string;
    canUndo: boolean;
}

/** Says that the newest file was taken back. */
export default function Withdrawn({ withdrawal, versionId, canUndo }: Props) {
    return (
        <Callout variant="warning" heading={`Withdrawn on ${day(withdrawal.at)}`}>
            {withdrawal.reason && <Text className="whitespace-pre-line wrap-anywhere">{withdrawal.reason}</Text>}
            <Text>
                {versionId
                    ? 'Others can still open this page and read this, but they no longer get the map or the file.'
                    : 'The owner has taken back this file, so its map and download are not available.'}
            </Text>
            {versionId && canUndo && (
                <Form action={`/versions/${versionId}/withdraw`} method="delete" options={{ preserveScroll: true }}>
                    <Button type="submit" size="sm">
                        Make available again
                    </Button>
                </Form>
            )}
        </Callout>
    );
}
