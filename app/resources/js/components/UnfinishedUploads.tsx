import { Callout, Text } from '@fluxui-dev/react';

import GiveUpUpload from '@/components/GiveUpUpload';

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
    if (uploads.length === 0) {
        return null;
    }

    return (
        <Callout
            variant="warning"
            heading={uploads.length === 1 ? 'An upload is not finished' : 'Some uploads are not finished'}
        >
            <Text>
                {canContinue && 'To continue, choose the same file below, in the browser that it was started in. '}
                An unfinished upload takes up storage until someone gives it up.
            </Text>
            <ul className="mt-2 flex flex-col gap-2">
                {uploads.map(({ id, name, size }) => (
                    <li key={id} className="flex flex-wrap items-center justify-between gap-2">
                        <Text className="min-w-0 wrap-anywhere">
                            {name} · {size}
                        </Text>
                        <GiveUpUpload versionId={id} name={name} />
                    </li>
                ))}
            </ul>
        </Callout>
    );
}
