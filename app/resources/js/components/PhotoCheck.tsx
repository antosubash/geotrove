import { Button, Callout, Heading, Link, Text } from '@fluxui-dev/react';
import { CheckIcon, ChevronLeftIcon, ChevronRightIcon, EyeIcon, EyeSlashIcon } from '@fluxui-dev/react/icons';
import { useEffect, useRef, useState } from 'react';

import { after, type CheckedPhoto, type Decision, decide, groupOf } from '@/lib/checking';
import { addressOf, doubts, takenAt } from '@/lib/photos';

/** Nobody has looked at a photo that was there for less than this. A second tap in a hurry would approve it unseen. */
const LEAST_LOOK_MS = 400;

/** How many photos are loaded ahead, so that the next one is there at once. */
const AHEAD = 3;

interface Props {
    /** As the server gave them. */
    given: CheckedPhoto[];
    photos: CheckedPhoto[];
    onChange: (change: (photos: CheckedPhoto[]) => CheckedPhoto[]) => void;
    /** What comes after the last photo. It gets what is still being stored. */
    end: (pending: Promise<unknown>) => React.ReactNode;
}

/** Shows one photo after the other. A decision leads to the next one at once, and is stored meanwhile. */
export default function PhotoCheck({ given, photos, onChange, end }: Props) {
    const [index, setIndex] = useState(0);
    const [problem, setProblem] = useState<{ index: number; text: string } | null>(null);
    const storing = useRef(new Map<string, Promise<unknown>>());
    const section = useRef<HTMLElement>(null);
    const seen = useRef<{ address: string; at: number }>(undefined);
    const [loaded, setLoaded] = useState<{ address: string; isBroken: boolean }>();

    const photo = photos[index];
    const address = photo && addressOf(photo, 'medium');
    const isLoaded = !!address && loaded?.address === address && !loaded.isBroken;
    const isAtEnd = !photo;

    // The keys work wherever the focus is inside the section, so it starts there, and stays when the buttons go.
    useEffect(() => section.current?.focus({ preventScroll: true }), [isAtEnd]);
    // The whole photo has to be in view, or the buttons would lie over its lower part and nobody would notice.
    useEffect(() => {
        if (photo) section.current?.scrollIntoView({ block: 'start' });
    }, [index, isLoaded]);
    useEffect(() => {
        for (const next of photos.slice(index + 1, index + 1 + AHEAD)) {
            new Image().src = addressOf(next, 'medium');
        }
    }, [photos, index]);

    const make = (decision: Decision) => {
        if (!photo || storing.current.has(photo.id)) return;
        // To hide a photo needs no look.
        if (decision !== 'withhold') {
            const { current } = seen;
            if (!isLoaded || current?.address !== address || Date.now() - current.at < LEAST_LOOK_MS) return;
        }
        const replace = (now: CheckedPhoto) =>
            onChange((before) => before.map((other) => (other.id === photo.id ? now : other)));
        replace(after(photo, decision));
        setProblem(null);
        const stored = decide(photo, decision)
            .catch((error: unknown) => {
                replace(photo);
                setProblem({ index, text: error instanceof Error ? error.message : 'It could not be stored.' });
            })
            .finally(() => storing.current.delete(photo.id));
        storing.current.set(photo.id, stored);
        if (decision !== 'show again') setIndex(index + 1);
    };
    const step = (by: number) => setIndex(Math.min(Math.max(index + by, 0), photos.length));

    const onKeyDown = (event: React.KeyboardEvent) => {
        if (event.ctrlKey || event.metaKey || event.altKey) return;
        const isOnControl = (event.target as Element).closest('a, button') !== null;
        if (event.key === 'ArrowRight') step(1);
        else if (event.key === 'ArrowLeft') step(-1);
        // A key that is held down would decide about photos that nobody has seen.
        else if (event.repeat && ['Enter', ' ', 'w', 'W'].includes(event.key)) event.preventDefault();
        else if (event.key.toLowerCase() === 'w' && photo && !photo.withheld) make('withhold');
        else if (event.key === 'Enter' && !isOnControl && photo && groupOf(photo) === 'open') make('check');
        else return;
        event.preventDefault();
    };

    return (
        <section
            ref={section}
            tabIndex={-1}
            aria-label="Photo to check"
            onKeyDown={onKeyDown}
            className="flex scroll-mt-2 flex-col gap-3 outline-none"
        >
            {problem && (
                <Callout variant="danger" heading={`${given[problem.index]?.name}: your decision is not stored`}>
                    <Text>{problem.text}</Text>
                    {problem.index !== index && (
                        <Button
                            size="sm"
                            className="self-start"
                            onClick={() => {
                                setIndex(problem.index);
                                setProblem(null);
                            }}
                        >
                            Go back to it
                        </Button>
                    )}
                </Callout>
            )}
            {photo && address ? (
                <>
                    <div role="status">
                        <Heading level={2} className="line-clamp-2 wrap-anywhere">
                            {photo.name}
                        </Heading>
                        <Text size="sm">
                            {index + 1} of {photos.length} in this list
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
                                className="block max-h-[50dvh] max-w-full"
                            />
                            {isLoaded &&
                                photo.unsure.map(({ edges: [left, top, right, bottom] }, place) => (
                                    <span
                                        key={place}
                                        aria-hidden
                                        className="pointer-events-none absolute outline-2 outline-offset-2 outline-amber-400 outline-dashed"
                                        style={{
                                            left: `${left * 100}%`,
                                            top: `${top * 100}%`,
                                            width: `${(right - left) * 100}%`,
                                            height: `${(bottom - top) * 100}%`,
                                        }}
                                    />
                                ))}
                        </div>
                    </div>
                    {loaded?.address === address && loaded.isBroken && (
                        <Text role="alert">
                            This photo cannot be loaded, so it cannot be checked now. Reload the page to try again.
                        </Text>
                    )}
                    <div className="sticky bottom-0 -mx-2 flex flex-wrap items-center gap-2 bg-white px-2 py-3 dark:bg-zinc-800">
                        <Button
                            icon={ChevronLeftIcon}
                            aria-label="Previous photo"
                            disabled={index === 0}
                            onClick={() => step(-1)}
                        />
                        <Button icon={ChevronRightIcon} aria-label="Next photo" onClick={() => step(1)} />
                        {photo.withheld ? (
                            <Button icon={EyeIcon} className="grow sm:grow-0" onClick={() => make('show again')}>
                                Stop withholding
                            </Button>
                        ) : (
                            <Button icon={EyeSlashIcon} className="grow sm:grow-0" onClick={() => make('withhold')}>
                                Withhold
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
                                Looks fine
                            </Button>
                        )}
                    </div>
                    {photo.withheld && (
                        <Text>
                            This photo is withheld.
                            {photo.state === 'cleaned' && ' It also still has to be checked.'}
                        </Text>
                    )}
                    <div className="flex flex-wrap justify-between gap-x-6 gap-y-1">
                        <Link href={addressOf(photo, 'full')} target="_blank" className="text-sm">
                            Open in full size
                        </Link>
                        <Text size="sm" className="max-sm:hidden">
                            Keys: Enter if it looks fine, W to withhold, ← and → to step
                        </Text>
                    </div>
                </>
            ) : (
                end(Promise.all(storing.current.values()))
            )}
        </section>
    );
}
