import { Button, Text } from '@/components/ui';
import { ChevronDownIcon, ChevronUpIcon } from '@heroicons/react/16/solid';
import type { Map } from 'maplibre-gl';
import { useEffect, useId, useState, type RefObject } from 'react';

import { t, tc } from '@/lib/i18n';
import { addressOf, photosIn, takenAt, type Photo, type PhotoPoints } from '@/lib/photos';

/** A longer list is of no use to read through. */
const LISTED = 60;

/** The photos on the shown part of the map, to open them without a pointer. */
export default function PhotosInView({
    map,
    points,
    button,
    onOpen,
}: {
    map: Map;
    points: PhotoPoints;
    button: RefObject<HTMLButtonElement | null>;
    /** All photos in view and the one that was picked, so that the next ones can be stepped through. */
    onOpen: (photos: Photo[], first: number) => void;
}) {
    const [open, setOpen] = useState(false);
    const [listed, setListed] = useState<Photo[]>([]);
    const list = useId();

    useEffect(() => {
        if (!open) {
            return;
        }
        const update = () => {
            const [[west, south], [east, north]] = map.getBounds().toArray();
            setListed(photosIn(points, [west!, south!, east!, north!]));
        };
        update();
        map.on('moveend', update);

        return () => {
            map.off('moveend', update);
        };
    }, [open, map, points]);

    return (
        <div className="flex flex-col gap-3">
            <Button
                ref={button}
                className="self-start"
                aria-controls={list}
                aria-expanded={open}
                iconTrailing={open ? ChevronUpIcon : ChevronDownIcon}
                onClick={() => setOpen(!open)}
            >
                {t('List the photos on this part of the map')}
            </Button>
            {/* Always there, so that a screen reader hears what is put into it, also when the map moves. */}
            <Text role="status" className="empty:sr-only">
                {open &&
                    [
                        tc(listed.length, ':count photo here', ':count photos here'),
                        listed.length > LISTED &&
                            t('The first :count are listed. Open one and step through, or zoom in', { count: LISTED }),
                    ]
                        .filter(Boolean)
                        .join('. ')}
            </Text>
            <div id={list}>
                {open && (
                    <ul className="flex flex-col gap-2">
                        {listed.slice(0, LISTED).map((photo, index) => (
                            <li key={photo.id}>
                                <button
                                    type="button"
                                    className="flex w-full items-center gap-3 rounded-lg border border-zinc-200 p-2 text-left dark:border-zinc-700"
                                    onClick={() => onOpen(listed, index)}
                                >
                                    <img
                                        src={addressOf(photo, 'small')}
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
                )}
            </div>
        </div>
    );
}
