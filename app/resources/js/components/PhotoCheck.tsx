import { Button, Callout, Heading, Link, Text } from '@/components/ui';
import { CheckIcon, PencilSquareIcon, EyeIcon, EyeSlashIcon } from '@heroicons/react/16/solid';
import { ChevronLeftIcon, ChevronRightIcon } from '@heroicons/react/20/solid';
import { Fragment, type Ref, useEffect, useImperativeHandle, useRef, useState } from 'react';
import { flushSync } from 'react-dom';

import { t, tc } from '@/lib/i18n';
import { after, type CheckedPhoto, type Decision, decide, groupOf } from '@/lib/checking';
import DeletePhoto from '@/components/DeletePhoto';
import MarkPlaces from '@/components/MarkPlaces';
import { addressOf, doubts, takenAt } from '@/lib/photos';
import { another, boxOf, type Edges, MOST_PLACES } from '@/lib/places';
import { useAskBeforeLeaving } from '@/lib/use-ask-before-leaving';

/** Nobody has looked at a photo that was there for less than this. A second tap in a hurry would approve it unseen. */
const LEAST_LOOK_MS = 400;

/** How many photos are loaded ahead, so that the next one is there at once. */
const AHEAD = 3;

/** Goes on once every decision is stored. If one is not, or places are still marked, it stays or does `otherwise`. */
type Leave = (go: () => void, otherwise?: () => void) => void;

export interface Leaving {
    leave: Leave;
}

interface Props {
    ref?: Ref<Leaving>;
    photos: CheckedPhoto[];
    onChange: (change: (photos: CheckedPhoto[]) => CheckedPhoto[]) => void;
    canDelete: boolean;
    /** What comes after the last photo. */
    end: (leave: Leave) => React.ReactNode;
}

/** Shows one photo after the other. A decision leads to the next one at once, and is stored meanwhile. */
export default function PhotoCheck({ ref, photos, onChange, canDelete, end }: Props) {
    const [index, setIndex] = useState(0);
    /** What is marked on this photo to be covered, while the person does that. */
    const [marked, setMarked] = useState<Edges[] | null>(null);
    // Each stays until the person settles it. Otherwise they would believe that a photo is withheld when it is not.
    const [problems, setProblems] = useState<{ id: string; name: string; text: string }[]>([]);
    const storing = useRef(new Map<string, Promise<boolean>>());
    const decidedAt = useRef(0);
    const [isStoring, setIsStoring] = useState(false);
    const hasProblems = problems.length > 0;
    const hasMarks = !!marked?.length;
    const isUnsettled = useRef(false);
    useEffect(() => {
        isUnsettled.current = hasProblems || hasMarks;
    }, [hasProblems, hasMarks]);
    const stopAsking = useAskBeforeLeaving(
        isStoring || hasProblems || hasMarks,
        hasMarks
            ? t('The places that you marked are not covered yet. Leave all the same?')
            : t('Not every decision is stored. Leave all the same?'),
    );
    const section = useRef<HTMLElement>(null);
    const seen = useRef<{ address: string; at: number }>(undefined);
    const [loaded, setLoaded] = useState<{ address: string; isBroken: boolean }>();

    const photo = photos[index];
    const address = photo && addressOf(photo, 'medium');
    const isLoaded = !!address && loaded?.address === address && !loaded.isBroken;
    const isAtEnd = !photo;
    const canDecide = !!photo && photo.state !== 'waiting' && photo.state !== 'deleted';

    // The keys work wherever the focus is inside the section, so it starts there, and comes back when a button goes.
    useEffect(() => {
        if (!section.current?.contains(document.activeElement)) section.current?.focus({ preventScroll: true });
    }, [isAtEnd, index, photo, problems, !marked?.length, !marked]);
    // The whole photo has to be in view, or the buttons would lie over its lower part and nobody would notice.
    useEffect(() => {
        if (photo) section.current?.scrollIntoView({ block: 'start' });
    }, [index, isLoaded]);
    useEffect(() => {
        for (const next of photos.slice(index + 1, index + 1 + AHEAD)) {
            new Image().src = addressOf(next, 'medium');
        }
    }, [photos, index]);

    const dismiss = (id: string) => setProblems((before) => before.filter((problem) => problem.id !== id));
    const leave: Leave = async (go, otherwise) => {
        let isStored = true;
        // The person may go on deciding and marking meanwhile.
        while (storing.current.size > 0) {
            isStored = !(await Promise.all(storing.current.values())).includes(false) && isStored;
        }
        if (!isStored || isUnsettled.current) {
            otherwise?.();
            return;
        }
        stopAsking();
        go();
    };
    useImperativeHandle(ref, () => ({ leave }));

    const make = (decision: Decision) => {
        if (!photo || storing.current.has(photo.id)) return;
        // The second click of a double click is not meant for the next photo.
        if (decision !== 'delete' && Date.now() - decidedAt.current < LEAST_LOOK_MS) return;
        // To hide a photo needs no look, and to delete one is asked for twice.
        if (decision !== 'withhold' && decision !== 'delete') {
            const { current } = seen;
            if (!isLoaded || current?.address !== address || Date.now() - current.at < LEAST_LOOK_MS) return;
        }
        const replace = (now: CheckedPhoto) =>
            onChange((before) => before.map((other) => (other.id === photo.id ? now : other)));
        decidedAt.current = Date.now();
        replace(after(photo, decision));
        dismiss(photo.id);
        setMarked(null);
        setIsStoring(true);
        const stored = decide(photo, decision)
            .then(() => true)
            .catch((error: unknown) => {
                const text = error instanceof Error ? error.message : t('It could not be stored.');
                replace(photo);
                setProblems((before) => [...before, { id: photo.id, name: photo.name, text }]);
                return false;
            })
            .finally(() => {
                storing.current.delete(photo.id);
                setIsStoring(storing.current.size > 0);
            });
        storing.current.set(photo.id, stored);
        if (decision !== 'show again') setIndex(index + 1);
    };
    /** Gives the new place the focus, so that the arrow keys move it. */
    const add = (places: Edges[]) => {
        if (places.length >= MOST_PLACES) return;
        flushSync(() => setMarked([...places, another(places.length)]));
        section.current?.querySelector<HTMLElement>('[data-place]:last-of-type')?.focus({ preventScroll: true });
    };
    const step = (by: number) => {
        setMarked(null);
        setIndex(Math.min(Math.max(index + by, 0), photos.length));
    };

    const onKeyDown = (event: React.KeyboardEvent) => {
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        // React passes on the keys of a dialog too, although it lies elsewhere in the page.
        if (!section.current?.contains(event.target as Node)) return;
        const isOnControl = (event.target as Element).closest('a, button') !== null;
        if (marked) {
            if (event.key !== 'Escape') return;
            setMarked(null);
        } else if (event.key === 'ArrowRight') step(1);
        else if (event.key === 'ArrowLeft') step(-1);
        // A key that is held down would decide about photos that nobody has seen.
        else if (event.repeat && ['Enter', ' ', 'w', 'W'].includes(event.key)) event.preventDefault();
        else if (event.key.toLowerCase() === 'w' && canDecide && !photo.withheld) make('withhold');
        else if (event.key.toLowerCase() === 'c' && canDecide && isLoaded) setMarked([]);
        else if (event.key === 'Enter' && !isOnControl && photo && groupOf(photo) === 'open') make('check');
        else return;
        event.preventDefault();
    };

    return (
        <section
            ref={section}
            tabIndex={-1}
            aria-label={t('Photo to check')}
            onKeyDown={onKeyDown}
            className="flex scroll-mt-2 flex-col gap-3 outline-none"
        >
            <div role="alert" className="empty:hidden">
                {/* One at a time, or they would push the photo out of view. */}
                {problems.slice(0, 1).map(({ id, name, text }) => (
                    <Callout key={id} variant="danger" heading={t('Your decision about :name is not stored', { name })}>
                        <Text>
                            {text}
                            {problems.length > 1 &&
                                ` ${tc(problems.length - 1, 'The same goes for :count more photo.', 'The same goes for :count more photos.')}`}
                        </Text>
                        <div className="flex flex-wrap gap-2">
                            {/* Not while places are marked, which would be lost. */}
                            {photo?.id !== id && !marked?.length && (
                                <Button
                                    size="sm"
                                    onClick={() => step(photos.findIndex((other) => other.id === id) - index)}
                                >
                                    {t('Go back to it')}
                                </Button>
                            )}
                            <Button
                                size="sm"
                                variant="ghost"
                                // A double click would also dismiss the next one, unread.
                                onClick={(event) => event.detail < 2 && dismiss(id)}
                            >
                                {t('Leave it as it is')}
                            </Button>
                        </div>
                    </Callout>
                ))}
            </div>
            {photo?.state === 'deleted' ? (
                <>
                    <Text role="status">{t(':name is deleted.', { name: photo.name })}</Text>
                    <div className="flex gap-2">
                        <Button aria-disabled={index === 0} onClick={() => step(-1)}>
                            {t('Previous photo')}
                        </Button>
                        <Button onClick={() => step(1)}>{t('Next photo')}</Button>
                    </div>
                </>
            ) : photo && address ? (
                <>
                    <div role="status">
                        <Heading level={2} className="line-clamp-2 wrap-anywhere">
                            {photo.name}
                        </Heading>
                        <Text size="sm">
                            {t(':number of :count in this list', { number: index + 1, count: photos.length })}
                            {photo.taken_at && ` · ${takenAt(photo.taken_at)}`}
                        </Text>
                        {photo.unsure.length > 0 && (
                            <Text size="sm" variant="strong">
                                {doubts([...new Set(photo.unsure.map((place) => place.reason))])}
                            </Text>
                        )}
                    </div>
                    <div className="flex min-h-40 justify-center rounded-lg bg-zinc-100 dark:bg-zinc-800">
                        {/* As large as the photo, so that the marks are at the right places. */}
                        <div className="relative w-fit self-center">
                            <img
                                key={address}
                                src={address}
                                alt={photo.name}
                                onLoad={() => {
                                    seen.current = { address, at: Date.now() };
                                    setLoaded({ address, isBroken: false });
                                }}
                                onError={() => setLoaded({ address, isBroken: true })}
                                className={`block max-w-full ${problems.length > 0 ? 'max-h-[40dvh]' : 'max-h-[50dvh]'}`}
                            />
                            {isLoaded &&
                                photo.unsure.map(({ edges }, place) => (
                                    <span
                                        key={place}
                                        aria-hidden
                                        className="pointer-events-none absolute outline-2 outline-offset-2 outline-amber-400 outline-dashed"
                                        style={boxOf(edges)}
                                    />
                                ))}
                            {isLoaded && marked && (
                                <MarkPlaces
                                    places={marked}
                                    onChange={setMarked}
                                    onEmptied={() => section.current?.focus({ preventScroll: true })}
                                />
                            )}
                        </div>
                    </div>
                    {loaded?.address === address && loaded.isBroken && (
                        <Text role="alert">
                            {t(
                                'This photo cannot be loaded, so it cannot be checked now. Reload the page to try again.',
                            )}
                        </Text>
                    )}
                    <div className="sticky bottom-0 -mx-2 flex flex-wrap items-center gap-2 bg-white px-2 py-3 dark:bg-zinc-800">
                        {/* Without the keys, a button would become another one in the same place and keep the focus. */}
                        {marked ? (
                            <Fragment key="mark">
                                <Button className="grow sm:grow-0" onClick={() => setMarked(null)}>
                                    {t('Cancel')}
                                </Button>
                                <Button
                                    className="grow sm:grow-0"
                                    aria-disabled={marked.length >= MOST_PLACES}
                                    onClick={() => add(marked)}
                                >
                                    {t('Add a place')}
                                </Button>
                                {marked.length > 0 && (
                                    <Button className="grow sm:grow-0" onClick={() => setMarked(marked.slice(0, -1))}>
                                        {t('Remove last')}
                                    </Button>
                                )}
                                <Button
                                    variant="primary"
                                    className="grow sm:grow-0"
                                    disabled={marked.length === 0}
                                    onClick={() => make(marked)}
                                >
                                    {marked.length > 1
                                        ? tc(marked.length, 'Cover :count place', 'Cover :count places')
                                        : t('Cover this place')}
                                </Button>
                            </Fragment>
                        ) : (
                            <Fragment key="decide">
                                <Button
                                    icon={ChevronLeftIcon}
                                    aria-label={t('Previous photo')}
                                    // Not `disabled`, which would take the focus away, and with it the keys.
                                    aria-disabled={index === 0}
                                    className={index === 0 ? 'opacity-50' : ''}
                                    onClick={() => step(-1)}
                                />
                                <Button icon={ChevronRightIcon} aria-label={t('Next photo')} onClick={() => step(1)} />
                                {canDecide &&
                                    (photo.withheld ? (
                                        <Button
                                            icon={EyeIcon}
                                            className="grow sm:grow-0"
                                            onClick={() => make('show again')}
                                        >
                                            {t('Stop withholding')}
                                        </Button>
                                    ) : (
                                        <Button
                                            icon={EyeSlashIcon}
                                            className="grow sm:grow-0"
                                            onClick={() => make('withhold')}
                                        >
                                            {t('Withhold')}
                                        </Button>
                                    ))}
                                {canDecide && (
                                    <Button
                                        icon={PencilSquareIcon}
                                        className="grow sm:grow-0"
                                        aria-disabled={!isLoaded}
                                        onClick={() => isLoaded && setMarked([])}
                                    >
                                        {t('Cover more')}
                                    </Button>
                                )}
                                {groupOf(photo) === 'open' && (
                                    <Button
                                        variant="primary"
                                        icon={CheckIcon}
                                        className={`grow sm:grow-0 ${isLoaded ? '' : 'opacity-60'}`}
                                        // Not `disabled`, which would take the focus away between two photos.
                                        aria-disabled={!isLoaded}
                                        onClick={() => make('check')}
                                    >
                                        {t('Looks fine')}
                                    </Button>
                                )}
                            </Fragment>
                        )}
                    </div>
                    {marked && (
                        <Text size="sm">
                            {t(
                                'Draw over what must not be seen. Two fingers zoom in. Tap a place to remove it. Afterwards the photo waits to be covered, and then has to be checked again.',
                            )}
                        </Text>
                    )}
                    {photo.state === 'waiting' && (
                        <Text>{t('This photo waits to be covered. Then it comes back to be checked.')}</Text>
                    )}
                    {photo.reported && canDecide && (
                        <Text>
                            {t('Someone has reported this photo, so others do not see it.')}{' '}
                            <Link href="/reports">{t('Decide about the report')}</Link>
                        </Text>
                    )}
                    {photo.withheld && canDecide && (
                        <Text>
                            {t('This photo is withheld.')}
                            {photo.state === 'cleaned' && ` ${t('It also still has to be checked.')}`}
                        </Text>
                    )}
                    <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-1">
                        <Link href={addressOf(photo, 'full')} target="_blank" className="text-sm">
                            {t('Open in full size')}
                        </Link>
                        {canDelete && canDecide && !marked && (
                            <DeletePhoto
                                // A new one for each photo, or a double click would delete the next one too.
                                key={photo.id}
                                name={photo.name}
                                focusAfter={() => section.current}
                                onDelete={async () => {
                                    // What was decided just before may still be on its way.
                                    if ((await storing.current.get(photo.id)) === false) {
                                        throw new Error(
                                            t(
                                                'Your last decision about this photo is not stored. Look at it again first.',
                                            ),
                                        );
                                    }
                                    make('delete');
                                }}
                            />
                        )}
                        <Text size="sm" className="max-sm:hidden">
                            {t('Keys: Enter if it looks fine, C to cover more, W to withhold, ← and → to step')}
                        </Text>
                    </div>
                </>
            ) : (
                end(leave)
            )}
        </section>
    );
}
