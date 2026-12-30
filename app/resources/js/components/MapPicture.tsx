import { MapIcon } from '@heroicons/react/24/outline';
import { useState } from 'react';

import { type DatasetKind, KindIcon } from '@/components/DatasetKindBadge';

/**
 * A small picture of a map in a list, or a sign if there is none or it does not come: that of the type, if it is known.
 * Give it the address as its `key`.
 */
export default function MapPicture({
    src,
    kind = null,
    className,
}: {
    src: string | null;
    kind?: DatasetKind | null;
    className: string;
}) {
    const [failed, setFailed] = useState(false);

    return (
        <div
            className={`grid grid-rows-[100%] place-items-center overflow-hidden bg-zinc-100 text-zinc-500 dark:bg-zinc-700 dark:text-zinc-300 ${className}`}
        >
            {src && !failed ? (
                <img
                    src={src}
                    // The title beside it says what it is.
                    alt=""
                    width={256}
                    height={256}
                    loading="lazy"
                    className="size-full object-cover"
                    onError={() => setFailed(true)}
                />
            ) : kind ? (
                <KindIcon kind={kind} className="size-7" />
            ) : (
                <MapIcon className="size-7" />
            )}
        </div>
    );
}
