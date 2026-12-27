import { Button, Callout, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useState } from 'react';

import { forgetVersion } from '@/lib/remembered-upload';
import { discardUpload } from '@/lib/uploader';

/** A file that has not arrived completely. Its storage is taken until then. */
export interface Unfinished {
    id: string;
    name: string;
    size: string;
}

interface Props {
    uploads: Unfinished[];
    /** Whether the form for the file is below. */
    canContinue: boolean;
}

export default function UnfinishedUploads({ uploads, canContinue }: Props) {
    const [isDiscarding, setIsDiscarding] = useState(false);
    const [error, setError] = useState<string>();

    if (uploads.length === 0) {
        return null;
    }

    const discard = async (id: string) => {
        setIsDiscarding(true);
        setError(undefined);
        try {
            await discardUpload(id);
            forgetVersion(id);
            router.reload({ only: ['unfinished', 'storage', 'latest'] });
        } catch (error) {
            setError(error instanceof Error ? error.message : 'Something went wrong in your browser.');
        } finally {
            setIsDiscarding(false);
        }
    };

    return (
        <Callout
            variant="warning"
            heading={uploads.length === 1 ? 'An upload is not finished' : 'Some uploads are not finished'}
        >
            <Text>
                {canContinue && 'To continue, choose the same file below, in the browser you started it in. '}
                Until you discard it, an unfinished upload takes up your storage.
            </Text>
            <ul className="mt-2 flex flex-col gap-2">
                {uploads.map(({ id, name, size }) => (
                    <li key={id} className="flex flex-wrap items-center justify-between gap-2">
                        <Text className="min-w-0 wrap-anywhere">
                            {name} · {size}
                        </Text>
                        <Button
                            size="sm"
                            aria-label={`Discard the upload of ${name}`}
                            disabled={isDiscarding}
                            onClick={() => void discard(id)}
                        >
                            Discard
                        </Button>
                    </li>
                ))}
            </ul>
            {error && (
                <Text role="alert" className="mt-2">
                    {error}
                </Text>
            )}
        </Callout>
    );
}
