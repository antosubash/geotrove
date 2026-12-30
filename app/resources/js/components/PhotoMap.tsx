import { Button, Callout, Heading, Input, Link, Text } from '@/components/ui';
import { ArrowDownTrayIcon } from '@heroicons/react/16/solid';
import { ChevronLeftIcon, ChevronRightIcon, XMarkIcon } from '@heroicons/react/20/solid';
import { Form, router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { licenceName } from '@/lib/licence';
import { t } from '@/lib/i18n';
import DeletePhoto, { deleteNow } from '@/components/DeletePhoto';
import NeedsTwoStep from '@/components/NeedsTwoStep';
import PhotosInView from '@/components/PhotosInView';
import ReportPhoto from '@/components/ReportPhoto';
import type { ReportForm } from '@/lib/reports';
import { addressOf, facing, named, type Photo, type PhotoPoints, takenAt } from '@/lib/photos';

type Loaded = typeof import('@/lib/photo-map');

interface Props {
    datasetId: string;
    /** Changes when the photos on the map have changed. */
    revision: string;
    /** A photo that is given a place. */
    placing: { id: string; name: string } | null;
    onPlace: (photo: { id: string; name: string } | null) => void;
    canEdit: boolean;
    reportForm: ReportForm | null;
    isOwner: boolean;
}

export default function PhotoMap({ datasetId, revision, placing, onPlace, canEdit, reportForm, isOwner }: Props) {
    const element = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<{ library: Loaded; map: ReturnType<Loaded['createPhotoMap']> }>();
    const [problem, setProblem] = useState<'ended' | 'two-step' | 'failed' | null>(null);
    // `opening` counts, so that each opening starts anew, also of a photo that is open already.
    const [chosen, setChosen] = useState<{ photos: Photo[]; first: number; opening: number }>({
        photos: [],
        first: 0,
        opening: 0,
    });
    const show = (photos: Photo[], first = 0) =>
        setChosen((before) => ({ photos, first, opening: before.opening + 1 }));
    const close = () => show([]);
    const [points, setPoints] = useState<PhotoPoints>();
    // Where the keyboard goes back to when a photo that was opened from the list is closed.
    const openedFrom = useRef<HTMLElement>(null);
    const listButton = useRef<HTMLButtonElement>(null);
    const [place, setPlace] = useState({ longitude: '', latitude: '' });

    // The map keeps the functions that it was made with.
    const isPlacing = useRef(false);
    isPlacing.current = placing !== null;
    const current = useRef<string>(undefined);
    current.current = placing?.id;

    useEffect(() => {
        const left = new AbortController();
        const open = async () => {
            const [library, response] = await Promise.all([
                // Only pages with a map download the library.
                import('@/lib/photo-map'),
                fetch(`/datasets/${datasetId}/images.geojson`, {
                    headers: { accept: 'application/json' },
                    signal: left.signal,
                }),
            ]);
            if (response.status === 404) {
                setProblem('ended');
                return;
            }
            if (response.status === 403) {
                setProblem('two-step');
                return;
            }
            if (!response.ok) {
                throw new Error(`The photos could not be loaded: ${response.status}`);
            }
            const points = (await response.json()) as PhotoPoints;
            const names = named(points.features.map(({ properties }) => properties));
            points.features.forEach((feature, index) => (feature.properties = names[index]!));
            if (left.signal.aborted || !element.current) {
                return;
            }
            setPoints(points);
            if (drawn) {
                drawn.library.setPhotos(drawn.map, points);
                // The one that is open may have been covered or changed as well.
                const fresh = new Map(points.features.map(({ properties }) => [properties.id, properties]));
                setChosen((before) => ({
                    ...before,
                    photos: before.photos.map((photo) => fresh.get(photo.id) ?? photo),
                }));
                return;
            }
            const map = library.createPhotoMap(element.current, points, {
                onPhotos: (photos) => {
                    openedFrom.current = null;
                    show(photos);
                },
                onPlace: (longitude, latitude) => {
                    if (isPlacing.current) setPlace({ longitude: String(longitude), latitude: String(latitude) });

                    return isPlacing.current;
                },
            });
            setDrawn({ library, map });
        };
        open().catch((error: unknown) => {
            if (!left.signal.aborted) {
                reportError(error);
                setProblem('failed');
            }
        });

        return () => left.abort();
    }, [datasetId, revision]);

    useEffect(() => () => drawn?.map.remove(), [drawn]);

    const prompt = useRef<HTMLDivElement>(null);
    useEffect(() => {
        setPlace({ longitude: '', latitude: '' });
        if (placing) {
            close();
            prompt.current?.focus({ preventScroll: true });
            prompt.current?.scrollIntoView({ behavior: 'smooth' });
        }
    }, [placing?.id]);

    const longitude = Number.parseFloat(place.longitude);
    const latitude = Number.parseFloat(place.latitude);
    const isPlace = Math.abs(longitude) <= 180 && Math.abs(latitude) <= 90;
    useEffect(() => {
        if (!drawn || !placing || !isPlace) {
            return;
        }
        const marker = drawn.library.markPlace(drawn.map, longitude, latitude);

        return () => {
            marker.remove();
        };
    }, [drawn, placing?.id, longitude, latitude, isPlace]);

    if (problem === 'ended') {
        return (
            <Callout variant="danger" heading={t('Your access to these photos has ended')}>
                <Text>{t('If you have been signed out instead, sign in and open this page again.')}</Text>
            </Callout>
        );
    }
    if (problem === 'two-step') {
        return <NeedsTwoStep />;
    }
    if (problem === 'failed') {
        return <Callout variant="warning" heading={t('The map cannot be shown. Reload the page to try again.')} />;
    }

    return (
        <div className="flex flex-col gap-4">
            {placing && (
                <div ref={prompt} tabIndex={-1} className="scroll-mt-4 outline-none">
                    <Callout heading={t('Tap the map where this photo was taken')}>
                        <div className="flex items-center gap-4">
                            <img
                                // It may be covered while this is open.
                                src={addressOf({ id: placing.id, run: revision }, 'small')}
                                alt=""
                                className="h-24 rounded-md bg-zinc-100 dark:bg-zinc-800"
                            />
                            <Text className="min-w-0 wrap-anywhere">{placing.name}</Text>
                        </div>
                    </Callout>
                </div>
            )}
            <div
                ref={element}
                role="region"
                aria-label={t('Map of the photos')}
                className="h-[60dvh] min-h-72 w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700"
            />
            {placing && (
                <Form
                    key={placing.id}
                    action={`/images/${placing.id}`}
                    method="patch"
                    options={{ preserveScroll: true, preserveState: true }}
                    onSuccess={() => {
                        // Unless another photo is being placed by now.
                        if (current.current === placing.id) onPlace(null);
                    }}
                    className="flex flex-col gap-4"
                >
                    <div className="grid grid-cols-2 gap-3">
                        <Input
                            type="number"
                            step="any"
                            min={-90}
                            max={90}
                            name="latitude"
                            label={t('Latitude')}
                            value={place.latitude}
                            onChange={(event) => setPlace({ ...place, latitude: event.target.value })}
                            required
                        />
                        <Input
                            type="number"
                            step="any"
                            min={-180}
                            max={180}
                            name="longitude"
                            label={t('Longitude')}
                            value={place.longitude}
                            onChange={(event) => setPlace({ ...place, longitude: event.target.value })}
                            required
                        />
                    </div>
                    <div className="flex gap-3">
                        <Button type="submit" variant="primary">
                            {t('Save place')}
                        </Button>
                        <Button variant="ghost" onClick={() => onPlace(null)}>
                            {t('Cancel')}
                        </Button>
                    </div>
                </Form>
            )}
            {chosen.photos.length > 0 && (
                <ChosenPhoto
                    key={chosen.opening}
                    photos={chosen.photos}
                    first={chosen.first}
                    onClose={() => {
                        close();
                        // The row is gone if the map was moved or the list closed since.
                        const row = openedFrom.current;
                        if (row) (row.isConnected ? row : listButton.current)?.focus();
                    }}
                    onMove={canEdit ? onPlace : undefined}
                    canDelete={isOwner}
                    reportForm={reportForm}
                    focusAfterwards={() => element.current?.querySelector('canvas')}
                />
            )}
            {drawn && points && !placing && (
                <PhotosInView
                    map={drawn.map}
                    points={points}
                    button={listButton}
                    onOpen={(photos, first) => {
                        openedFrom.current = document.activeElement as HTMLElement;
                        show(photos, first);
                    }}
                />
            )}
        </div>
    );
}

/** The photo that was tapped, or one after the other if several are at that place. */
function ChosenPhoto({
    photos,
    first,
    onClose,
    onMove,
    canDelete,
    reportForm,
    focusAfterwards,
}: {
    photos: Photo[];
    /** Which of them to show first. */
    first: number;
    onClose: () => void;
    /** Only for those who may give a photo another place. */
    onMove?: (photo: Photo) => void;
    canDelete: boolean;
    reportForm: ReportForm | null;
    /** What gets it once the photo is gone, because it was deleted or reported. */
    focusAfterwards: () => HTMLElement | null | undefined;
}) {
    const section = useRef<HTMLElement>(null);
    // It opens below the map, where a phone may not show it.
    useEffect(() => section.current?.focus(), []);
    const [index, setIndex] = useState(first);
    const photo = photos[index]!;
    const facts = [
        photo.taken_at && takenAt(photo.taken_at),
        typeof photo.direction === 'number' && t('Facing :direction', { direction: facing(photo.direction) }),
        photo.licence ? licenceName(photo.licence) : t('Licence unknown'),
    ].filter(Boolean);

    return (
        <section
            ref={section}
            tabIndex={-1}
            aria-label={t('Photo')}
            className="flex scroll-mt-4 flex-col gap-3 outline-none"
        >
            <div className="flex items-start justify-between gap-3">
                <Heading level={2} className="min-w-0 wrap-anywhere">
                    {photo.name}
                </Heading>
                <Button
                    size="sm"
                    variant="ghost"
                    icon={XMarkIcon}
                    aria-label={t('Close the photo')}
                    onClick={onClose}
                />
            </div>
            <Link href={addressOf(photo, 'full')} target="_blank" className="block">
                {/* A fresh element, so that the last photo does not stand under this name while this one loads. */}
                <img
                    key={`${photo.id}-${photo.run}`}
                    src={addressOf(photo, 'medium')}
                    alt={photo.name}
                    className="max-h-[70dvh] min-h-40 w-full rounded-lg bg-zinc-100 object-contain dark:bg-zinc-800"
                />
            </Link>
            <Text>{facts.join(' · ')}</Text>
            {photo.state === 'waiting' && <Text>{t('Faces and number plates are not covered yet.')}</Text>}
            {photo.withheld ? (
                <Text>{t('This photo is withheld.')}</Text>
            ) : (
                photo.state === 'cleaned' && <Text>{t('Nobody has checked this photo yet.')}</Text>
            )}
            <div className="flex flex-wrap items-center gap-3">
                {photos.length > 1 && (
                    <>
                        <Button
                            icon={ChevronLeftIcon}
                            aria-label={t('Previous photo')}
                            disabled={index === 0}
                            onClick={() => setIndex(index - 1)}
                        />
                        <Text>{t(':number of :count here', { number: index + 1, count: photos.length })}</Text>
                        <Button
                            icon={ChevronRightIcon}
                            aria-label={t('Next photo')}
                            disabled={index === photos.length - 1}
                            onClick={() => setIndex(index + 1)}
                        />
                    </>
                )}
                {/* A plain link: the browser saves the file, which Inertia cannot. */}
                {photo.original && (
                    <Button href={`/images/${photo.id}/original`} render={<a />} icon={ArrowDownTrayIcon}>
                        {t('Download original')}
                    </Button>
                )}
                {onMove && <Button onClick={() => onMove(photo)}>{t('Move on the map')}</Button>}
                {reportForm && (
                    <ReportPhoto
                        key={photo.id}
                        photo={photo}
                        form={reportForm}
                        focusAfter={focusAfterwards}
                        onReported={() => {
                            onClose();
                            router.reload({ only: ['photos'] });
                        }}
                    />
                )}
                {canDelete && (
                    <DeletePhoto
                        name={photo.name}
                        focusAfter={focusAfterwards}
                        onDelete={async () => {
                            await deleteNow(photo);
                            onClose();
                            router.reload({ only: ['photos', 'uploads.storage'] });
                        }}
                    />
                )}
            </div>
        </section>
    );
}
