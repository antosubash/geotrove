import { Button, Text } from '@fluxui-dev/react';
import { ChevronDownIcon, ChevronUpIcon } from '@fluxui-dev/react/icons';
import type { Map } from 'maplibre-gl';
import { useEffect, useState } from 'react';

import { photos as countOf, photosIn, takenAt, type Photo, type PhotoPoints } from '@/lib/photos';

/** A longer list is of no use to read through. */
const LISTED = 60;

/** The photos on the shown part of the map, to open them without a pointer. */
export default function PhotosInView({
    map,
    points,
    onOpen,
}: {
    map: Map;
    points: PhotoPoints;
    onOpen: (photo: Photo) => void;
}) {
    const [open, setOpen] = useState(false);
    const [listed, setListed] = useState<Photo[]>([]);

    useEffect(() => {
        if (!open) {
            return;
        }
        const list = () => {
            const [[west, south], [east, north]] = map.getBounds().toArray();
            setListed(photosIn(points, [west!, south!, east!, north!]));
        };
        list();
        map.on('moveend', list);

        return () => {
            map.off('moveend', list);
        };
    }, [open, map, points]);

    return (
        <div className="flex flex-col gap-3">
            <Button
                className="self-start"
                aria-expanded={open}
                iconTrailing={open ? ChevronUpIcon : ChevronDownIcon}
                onClick={() => setOpen(!open)}
            >
                List the photos on this part of the map
            </Button>
            {open && (
                <>
                    {/* Said again when the map moves. */}
                    <Text role="status">
                        {countOf(listed.length)} here
                        {listed.length > LISTED && `. The first ${LISTED} are listed; zoom in to see the rest`}
                    </Text>
                    <ul className="flex flex-col gap-2">
                        {listed.slice(0, LISTED).map((photo) => (
                            <li key={photo.id}>
                                <button
                                    type="button"
                                    className="flex w-full items-center gap-3 rounded-lg border border-zinc-200 p-2 text-left dark:border-zinc-700"
                                    onClick={() => onOpen(photo)}
                                >
                                    <img
                                        src={`/images/${photo.id}/small`}
                                        alt=""
                                        loading="lazy"
                                        className="size-16 shrink-0 rounded-md bg-zinc-100 object-cover dark:bg-zinc-800"
                                    />
                                    <span className="min-w-0 text-sm">
                                        <span className="block font-medium wrap-anywhere">{photo.name}</span>
                                        {photo.taken_at && (
                                            <span className="block text-zinc-500 dark:text-zinc-400">
                                                {takenAt(photo.taken_at)}
                                            </span>
                                        )}
                                    </span>
                                </button>
                            </li>
                        ))}
                    </ul>
                </>
            )}
        </div>
    );
}
