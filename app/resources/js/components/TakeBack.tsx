import { Button } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';

/** Takes back a request for access that nobody has answered. */
export default function TakeBack({ id }: { id: string }) {
    const [isBusy, setIsBusy] = useState(false);

    return (
        <Button
            size="sm"
            disabled={isBusy}
            onClick={() =>
                router.delete(`/access-requests/${id}`, {
                    preserveScroll: true,
                    onStart: () => setIsBusy(true),
                    onFinish: () => setIsBusy(false),
                    onHttpException: () => {
                        // The owner has answered in the meantime, which the page then shows.
                        router.reload();
                        return false;
                    },
                })
            }
        >
            {t('Take the request back')}
        </Button>
    );
}
