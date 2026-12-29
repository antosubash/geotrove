import { Button } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

/** Takes back what this person has sent and nobody has answered. */
export default function TakeBack({ path, label }: { path: string; label: string }) {
    const [isBusy, setIsBusy] = useState(false);

    return (
        <Button
            size="sm"
            disabled={isBusy}
            onClick={() =>
                router.delete(path, {
                    preserveScroll: true,
                    onStart: () => setIsBusy(true),
                    onFinish: () => setIsBusy(false),
                    onHttpException: () => {
                        // Someone has answered in the meantime, which the page then shows.
                        router.reload();
                        return false;
                    },
                })
            }
        >
            {label}
        </Button>
    );
}
