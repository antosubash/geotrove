import { Button, Callout, Heading, Link, Text } from '@fluxui-dev/react';

import { addressOf, doubts, type PhotoList, photos, takenAt, type UnsureList } from '@/lib/photos';

interface UnplacedProps {
    list: PhotoList;
    placing: string | undefined;
    onPlace: (photo: { id: string; name: string }) => void;
}

/** The photos that wait for a place. */
export function UnplacedPhotos({ list, placing, onPlace }: UnplacedProps) {
    if (list.count === 0) {
        return null;
    }

    return (
        <section className="flex flex-col gap-3">
            <Heading size="lg" level={2}>
                Without a place
            </Heading>
            <Text>
                {photos(list.count)} did not say where {list.count === 1 ? 'it was' : 'they were'} taken.
                {list.count > list.photos.length && ` Here are the first ${list.photos.length}.`}
            </Text>
            <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                {list.photos.map((photo) => (
                    <li key={photo.id} className="flex items-center gap-4 py-3">
                        <img
                            src={addressOf(photo, 'small')}
                            alt=""
                            loading="lazy"
                            className="size-16 shrink-0 rounded-md bg-zinc-100 object-cover dark:bg-zinc-800"
                        />
                        <div className="min-w-0 grow">
                            <Text variant="strong" className="wrap-anywhere">
                                {photo.name}
                            </Text>
                            {photo.taken_at && <Text size="sm">{takenAt(photo.taken_at)}</Text>}
                        </div>
                        <Button
                            size="sm"
                            disabled={placing === photo.id}
                            aria-label={`Place ${photo.name} on the map`}
                            onClick={() => onPlace(photo)}
                        >
                            Place
                        </Button>
                    </li>
                ))}
            </ul>
        </section>
    );
}

/** The covered photos to look at first, with the reasons of each. */
export function UnsurePhotos({ list }: { list: UnsureList }) {
    if (list.count === 0) {
        return null;
    }

    return (
        <section className="flex flex-col gap-3">
            <Heading size="lg" level={2}>
                Look at these first
            </Heading>
            <Text>
                The program was unsure about {photos(list.count)}. It can also miss a face or a number plate without a
                sign of doubt.
                {list.count > list.photos.length && ` Here are the first ${list.photos.length}.`}
            </Text>
            <ul className="divide-y divide-zinc-200 dark:divide-zinc-700">
                {list.photos.map((photo) => (
                    <li key={photo.id} className="flex items-center gap-4 py-3">
                        <img
                            src={addressOf(photo, 'small')}
                            alt=""
                            loading="lazy"
                            className="size-16 shrink-0 rounded-md bg-zinc-100 object-cover dark:bg-zinc-800"
                        />
                        <div className="min-w-0 grow">
                            <Link href={addressOf(photo, 'full')} target="_blank" className="wrap-anywhere">
                                {photo.name}
                            </Link>
                            <Text size="sm">{doubts(photo.reasons)}</Text>
                        </div>
                    </li>
                ))}
            </ul>
        </section>
    );
}

/** The photos that could not be read or covered, with the reason of each. */
export function FailedPhotos({ list }: { list: PhotoList }) {
    if (list.count === 0) {
        return null;
    }

    return (
        <Callout variant="warning" heading={`${photos(list.count)} could not be used`}>
            <ul className="flex flex-col gap-1">
                {list.photos.map((photo) => (
                    <li key={photo.id}>
                        <Text className="wrap-anywhere">
                            {photo.name}: {photo.reason}
                        </Text>
                    </li>
                ))}
            </ul>
            {list.count > list.photos.length && <Text>These are the first {list.photos.length}.</Text>}
        </Callout>
    );
}
