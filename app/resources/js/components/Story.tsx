/** A story for its readers: the text scrolls, and its one map follows the section that is read. */

import { ChevronDownIcon, ChevronUpIcon } from '@heroicons/react/16/solid';
// The larger ones are drawn for a button with nothing but the icon.
import { ChevronDownIcon as LargeDownIcon, ChevronUpIcon as LargeUpIcon } from '@heroicons/react/20/solid';
import { Button, Text } from '@/components/ui';
import { router } from '@inertiajs/react';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

import Chart from '@/components/Chart';
import MapKeys from '@/components/MapKeys';
import Markdown from '@/components/Markdown';
import PresentationMap, { type DrawnMap } from '@/components/PresentationMap';
import StoryPhoto from '@/components/StoryPhoto';
import { kindOf } from '@/lib/chart';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { mapLayers, type ContentLayer, type Source, type PhotoAbout } from '@/lib/presentation';
import { isFramed } from '@/lib/reader-requests';
import { anchorOf, cameraOf, layersAt, sectionAt, sectionOfHash, type ReadSection } from '@/lib/story';

interface Props {
    /** The page where its charts are read, such as `/presentations/…`. */
    readAt: string;
    content: { layers?: ContentLayer[]; view?: MapVersion['bounds'] | null; sections: ReadSection[] };
    maps: Record<string, MapVersion>;
    sources: Source[];
    /** By the id of the photo. */
    photos: Record<string, PhotoAbout>;
    /** Where the map goes if it fills the window, and `null` until that is there. */
    stage?: HTMLElement | null;
}

export default function Story({ readAt, content, maps, sources, photos, stage }: Props) {
    const { sections } = content;
    const [active, setActive] = useState(0);
    const list = useRef<HTMLDivElement>(null);
    const column = useRef<HTMLDivElement>(null);
    const isStaged = stage !== undefined;
    const framed = isFramed();
    /** What holds the map in its place. */
    const holder = () => (isStaged ? document.querySelector<HTMLElement>('.map-ground') : column.current);
    const items = () => [...(list.current?.children ?? [])] as HTMLElement[];

    /** Puts a section where it is read: below the map, or at the top if the map is beside the text. */
    const bring = (index: number) => {
        const item = items()[index];
        if (!item) return;
        const map = holder();
        // On a screen too low for both, the map scrolls away and leaves the whole height to the text.
        const covers = map && !isBeside(map, item) && getComputedStyle(map).position === 'sticky';
        const above = covers ? map.offsetHeight : 0;
        const scroller = scrollerOf(item);
        // Not `scrollIntoView`, which would add the room that the page keeps free for fields under the map.
        const by = item.getBoundingClientRect().top - (scroller?.getBoundingClientRect().top ?? 0) - above - 8;
        (scroller ?? window).scrollBy({ top: by });
    };

    /** A link or button that is reached with the keyboard must not lie under the map. */
    const uncover = (focused: HTMLElement) => {
        requestAnimationFrame(() => {
            const map = holder();
            // Not after a tap or a click, which was on what can be seen: the page must not jump under the pointer.
            if (!map || isBeside(map, focused) || !focused.matches(':focus-visible')) return;
            const by = focused.getBoundingClientRect().top - map.getBoundingClientRect().bottom - 8;
            if (by < 0) (scrollerOf(focused) ?? window).scrollBy({ top: by });
        });
    };

    useEffect(() => {
        let frame = 0;
        const read = () => {
            frame = 0;
            const all = items();
            if (all.length === 0) return;
            const map = holder();
            const edge = scrollerOf(all[0])?.getBoundingClientRect().top ?? 0;
            const top = map && !isBeside(map, all[0]) ? Math.max(edge, map.getBoundingClientRect().bottom) : edge;
            const tops = all.map((item) => item.getBoundingClientRect().top);
            setActive(sectionAt(tops, top + (window.innerHeight - top) * 0.4));
        };
        const later = () => {
            frame ||= requestAnimationFrame(read);
        };

        // A link to a section opens the story there. The page jumps to its top once it is there, and charts that arrive
        // push the section down, so it is brought back for a moment, or until the reader does something themselves.
        const linked = sectionOfHash(window.location.hash, sections);
        let held = linked >= 0;
        const hold = () => held && bring(linked);
        const grown = new ResizeObserver(hold);
        const letGo = () => {
            held = false;
            grown.disconnect();
            LET_GO.forEach((event) => window.removeEventListener(event, letGo));
        };
        const enough = setTimeout(letGo, 3000);
        // A chart that arrives or a table that opens moves the sections without a scroll.
        const resized = new ResizeObserver(() => later());
        const onScroll = () => {
            hold();
            later();
        };
        const start = requestAnimationFrame(() => {
            if (held) {
                grown.observe(list.current!.parentElement!);
                LET_GO.forEach((event) => window.addEventListener(event, letGo, { passive: true }));
            }
            resized.observe(list.current!);
            document.addEventListener('scroll', onScroll, { capture: true, passive: true });
            window.addEventListener('resize', later);
            read();
        });

        return () => {
            letGo();
            clearTimeout(enough);
            resized.disconnect();
            cancelAnimationFrame(start);
            cancelAnimationFrame(frame);
            document.removeEventListener('scroll', onScroll, { capture: true });
            window.removeEventListener('resize', later);
        };
    }, []);

    // The address names the section that is read, so that a link shows the same. The first needs no name.
    const moved = useRef(false);
    useEffect(() => {
        moved.current ||= active > 0;
        // Nobody sees the address of a frame, and it has no pages to keep it for.
        if (!moved.current || framed) return;
        const { pathname, search } = window.location;
        const hash = active > 0 ? `#${anchorOf(sections[active])}` : '';
        router.replace({ url: pathname + search + hash, preserveState: true, preserveScroll: true });
    }, [active]);

    // A link that the keyboard reaches must not lie under the buttons at the bottom of a frame.
    useEffect(() => {
        if (framed) document.documentElement.style.scrollPaddingBottom = '4rem';
    }, []);

    const layers = content.layers ?? [];

    const steps = sections.length > 1 && (
        <Steps active={active} total={sections.length} isFloating={isStaged} onStep={bring} />
    );
    const map = layers.length > 0 && (
        <StoryMap
            layers={layers}
            maps={maps}
            sources={sources}
            section={sections[active]}
            opening={content.view ?? null}
            steps={!framed && steps}
            filling={isStaged}
        />
    );

    const story = (
        <div className={isStaged ? '' : 'flex flex-col gap-6 lg:flex-row-reverse lg:items-start'}>
            {isStaged && stage && map && createPortal(map, stage)}
            {!isStaged && map && (
                // Stays on the screen while the text scrolls, unless the screen is too low for both.
                <div
                    ref={column}
                    className="pinned-map z-10 flex flex-col gap-2 bg-zinc-50 py-2 lg:w-3/5 lg:bg-white dark:bg-zinc-900 lg:dark:bg-zinc-800 [@media(height>=36rem)]:sticky [@media(height>=36rem)]:top-0"
                >
                    {map}
                </div>
            )}
            <div ref={list} className="flex min-w-0 flex-col gap-10 lg:flex-1" onFocus={(e) => uncover(e.target)}>
                {sections.map((section, index) => (
                    <section
                        key={section.id}
                        // No `id` of the name in the address: the browser would scroll to it, under the map.
                        data-section={anchorOf(section)}
                        aria-label={t('Section :number', { number: index + 1 })}
                        aria-current={index === active ? 'step' : undefined}
                        // As high as the space above the reading line, or a short one would give way to the next as soon
                        // as it is brought there. The last has room to be scrolled up to it.
                        className={`flex min-h-[40dvh] flex-col gap-4 last:min-h-[60dvh] ${
                            isStaged
                                ? `border-s-4 ps-4 ${index === active ? 'border-gold' : 'border-zinc-200 dark:border-zinc-700'}`
                                : ''
                        }`}
                    >
                        {section.text && <Markdown text={section.text} />}
                        {section.photo && <StoryPhoto photo={section.photo} about={photos[section.photo.image_id]} />}
                        {section.chart && (
                            <Chart chart={section.chart} kind={kindOf(section.chart.question)} readAt={readAt} />
                        )}
                    </section>
                ))}
            </div>
        </div>
    );

    if (!framed || !steps) return story;

    return (
        <div className="flex flex-col gap-4 pb-16">
            <Text size="sm">
                {t('This story scrolls inside its frame. The buttons at the bottom lead through it.')}
            </Text>
            {story}
            <div className="fixed inset-x-0 bottom-0 z-20 border-t border-zinc-200 bg-white p-2 dark:border-zinc-700 dark:bg-zinc-900 print:hidden">
                {steps}
            </div>
        </div>
    );
}

/** What scrolls around an element, if not the whole page. */
function scrollerOf(element: HTMLElement): HTMLElement | undefined {
    for (let outer = element.parentElement; outer && outer !== document.body; outer = outer.parentElement) {
        const { overflowY } = getComputedStyle(outer);
        if ((overflowY === 'auto' || overflowY === 'scroll') && outer.scrollHeight > outer.clientHeight) return outer;
    }

    return undefined;
}

/** What a reader does before the page stops bringing back the section of a link. */
const LET_GO = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;

const isBeside = (map: HTMLElement, item: HTMLElement) =>
    item.getBoundingClientRect().left < map.getBoundingClientRect().left;

interface StoryMapProps {
    layers: ContentLayer[];
    maps: Record<string, MapVersion>;
    sources: Source[];
    section: ReadSection | undefined;
    opening: MapVersion['bounds'] | null;
    /** The buttons that lead through the sections. */
    steps: ReactNode;
    /** The map fills the window, and what belongs to it lies over it. */
    filling: boolean;
}

function StoryMap({ layers, maps, sources, section, opening, steps, filling }: StoryMapProps) {
    // What the reader switched themselves holds until the story goes on.
    const [changes, setChanges] = useState<{ at?: string; of: Record<string, Partial<MapLayer>> }>({ of: {} });
    // A layer that the reader may not see any more is off the map and out of the list, without a word.
    const [ended, setEnded] = useState<string[]>([]);
    const [zoom, setZoom] = useState<number>();
    const [map, setMap] = useState<DrawnMap>();

    const asSaid = mapLayers(layersAt(layers, section), maps, sources).filter((layer) => !ended.includes(layer.id));
    if (changes.at !== undefined && changes.at !== section?.id) setChanges({ of: {} });
    const own = changes.at === section?.id ? changes.of : {};
    const shown = asSaid.map((layer) => ({ ...layer, ...own[layer.id] }));

    const hasMoved = useRef(false);
    useEffect(() => {
        const camera = section && map ? cameraOf(section, opening, asSaid) : null;
        if (!camera) return;
        const [west, south, east, north] = camera.box;
        // The first place is there at once. Later ones are flown to, unless the reader asks for less motion.
        const jumps = !hasMoved.current || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        hasMoved.current = true;
        map!.fitBounds(
            [
                [west, south],
                [east, north],
            ],
            { padding: camera.padding, maxZoom: camera.maxZoom, linear: jumps, animate: !jumps },
        );
    }, [section?.id, map]);

    const keys = (
        <MapKeys
            layers={shown}
            zoom={zoom}
            onChange={(id, change) => setChanges({ at: section?.id, of: { ...own, [id]: { ...own[id], ...change } } })}
        />
    );
    const drawing = (
        <PresentationMap
            layers={shown}
            view={opening}
            height="h-[38dvh] min-h-52 lg:h-[60dvh]"
            filling={filling}
            onZoom={setZoom}
            onMap={setMap}
            onLayerEnded={(id) => setEnded((all) => [...all, id])}
        />
    );

    if (filling) {
        return (
            <>
                {drawing}
                {/* The map can be moved between the two. */}
                <div className="pointer-events-none absolute inset-x-2 bottom-2 z-10 flex items-end justify-between gap-2 *:pointer-events-auto lg:inset-x-4 lg:bottom-4 lg:justify-start">
                    <details className="min-w-0 rounded-xl bg-white px-4 shadow-lg open:w-72 dark:bg-zinc-800">
                        <summary className="cursor-pointer py-3 text-sm font-medium text-zinc-800 dark:text-white">
                            {t('Legend')}
                        </summary>
                        <div className="max-h-[22svh] overflow-y-auto pt-1 pb-4 lg:max-h-[50dvh]">{keys}</div>
                    </details>
                    {steps}
                </div>
            </>
        );
    }

    return (
        <>
            {drawing}
            <details>
                <summary className="cursor-pointer py-1 text-sm text-zinc-600 dark:text-zinc-300">
                    {t('Legend')}
                </summary>
                <div className="max-h-[25dvh] overflow-y-auto py-2">{keys}</div>
            </details>
            {steps}
        </>
    );
}

interface StepsProps {
    active: number;
    total: number;
    /** Over the map there is room for the signs only. */
    isFloating: boolean;
    onStep: (index: number) => void;
}

/** Leads to the section before and to the next. */
function Steps({ active, total, isFloating, onStep }: StepsProps) {
    const [previous, next] = [t('Previous'), t('Next')];

    return (
        <nav
            className={`flex items-center ${
                isFloating
                    ? 'shrink-0 gap-1 rounded-xl bg-white p-1 shadow-lg dark:bg-zinc-800 print:hidden'
                    : 'justify-between gap-3'
            }`}
            aria-label={t('Sections')}
        >
            <Button
                size={isFloating ? 'base' : 'sm'}
                className={isFloating ? 'size-11' : ''}
                variant={isFloating ? 'ghost' : 'outline'}
                icon={isFloating ? LargeUpIcon : ChevronUpIcon}
                disabled={active === 0}
                aria-label={isFloating ? previous : undefined}
                onClick={() => onStep(active - 1)}
            >
                {!isFloating && previous}
            </Button>
            <Text className="tabular-nums">{t(':number of :total', { number: active + 1, total })}</Text>
            <Button
                size={isFloating ? 'base' : 'sm'}
                className={isFloating ? 'size-11' : ''}
                variant={isFloating ? 'ghost' : 'outline'}
                icon={isFloating ? LargeDownIcon : ChevronDownIcon}
                disabled={active === total - 1}
                aria-label={isFloating ? next : undefined}
                onClick={() => onStep(active + 1)}
            >
                {!isFloating && next}
            </Button>
        </nav>
    );
}
