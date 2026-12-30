import { Button, Callout, Input, Select, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

import { ClassLegend, LayerLegend } from '@/components/MapLegend';
import NeedsTwoStep from '@/components/NeedsTwoStep';
import TimeSlider from '@/components/TimeSlider';
import { BASEMAPS, type BasemapId, basemapOf, DEFAULT_BASEMAP } from '@/lib/basemaps';
import { useBesideMap } from '@/lib/beside-map';
import { clearOf } from '@/lib/clear-of';
import { msg, t } from '@/lib/i18n';
import type { Ended, Look, MapAt, MapVersion, Ramp } from '@/lib/dataset-map';
import { fieldsFor, lookFrom } from '@/lib/look';
import { missingShapes } from '@/lib/missing-shapes';
import { atFromSearch, mapAt, searchWith } from '@/lib/series';
import type { Style } from '@/lib/style';

type Loaded = typeof import('@/lib/dataset-map');

export const RAMPS: Record<Ramp, { name: string; gradient: string }> = {
    viridis: {
        name: msg('Viridis'),
        gradient: 'linear-gradient(to right, #440154, #3b528b, #21918c, #5ec962, #fde725)',
    },
    magma: { name: msg('Magma'), gradient: 'linear-gradient(to right, #000004, #51127c, #b73779, #fc8961, #fcfdbf)' },
    grey: { name: msg('Grey'), gradient: 'linear-gradient(to right, #000000, #ffffff)' },
};

type DatasetMapProps = {
    version: MapVersion;
    /** A style that the editor tries out. The visitor then has no controls of their own. */
    preview?: Style | null;
    /**
     * Keeps a smaller map at the top of a phone's screen while the page scrolls. The map and what belongs to it then
     * join the column that holds them, which is how far the map can stay.
     */
    pinned?: boolean;
    /** The variable of a NetCDF file that the editor works on, and how the map says that another was chosen. */
    onVariable?: (variable: number) => void;
    /** On another website: the map fills the frame, and there is only its legend and time slider beside it. */
    embedded?: boolean;
    /** The map of a page that it fills. What belongs to it lies over it, or on a phone goes into `legendIn`. */
    filling?: boolean;
    legendIn?: HTMLElement | null;
    /** Gets the map once it is made. */
    onMap?: (map: Awaited<ReturnType<Loaded['createDatasetMap']>>) => void;
};

/** Give it the version's id as its `key`, so that another version starts afresh. */
export default function DatasetMap({
    version,
    preview,
    pinned = false,
    embedded = false,
    filling = false,
    legendIn = null,
    onVariable,
    onMap,
}: DatasetMapProps) {
    const editing = preview !== undefined;
    const beside = useBesideMap();
    const series = version.series;
    // A link to the page may name the map. The editor starts with the first.
    const [at, setAt] = useState<MapAt>(() =>
        series && !editing ? atFromSearch(window.location.search, series) : { variable: 0, step: 0 },
    );
    const [playing, setPlaying] = useState(false);
    /** What is on the screen, to compare with what is asked for. */
    const [settled, setSettled] = useState<string>();
    const current = series ? mapAt(version, at) : version;
    const style = editing ? preview : current.style;
    const element = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<{ library: Loaded; map: Awaited<ReturnType<Loaded['createDatasetMap']>> }>();
    const [problem, setProblem] = useState<Ended | 'failed' | null>(null);
    const [zoom, setZoom] = useState<number>();
    // Kept here, so that a choice made while the map still loads is not lost.
    const [chosen, setChosen] = useState<Look>();
    const [hidden, setHidden] = useState<string[]>([]);
    const [basemap, setBasemap] = useState<BasemapId>(DEFAULT_BASEMAP);
    const [opacity, setOpacity] = useState(1);
    // The page asks again while a newer upload converts, and the map stays as it is then.
    const opened = useRef(version);

    useEffect(() => {
        let left = false;
        let remove: (() => void) | undefined;
        const open = async () => {
            // Only pages with a map download the library.
            const library = await import('@/lib/dataset-map');
            if (left || !element.current) {
                return;
            }
            let removed = false;
            const map = await library.createDatasetMap(element.current, mapAt(opened.current, at), {
                onEnded: (reason) => {
                    removed = true;
                    setProblem(reason);
                },
                clear: filling ? clearOf(element.current) : undefined,
            });
            remove = () => {
                if (!removed) map.remove();
            };
            if (left) {
                remove();
                return;
            }
            map.on('zoomend', () => setZoom(map.getZoom()));
            setZoom(map.getZoom());
            setDrawn({ library, map });
            onMap?.(map);
        };
        open().catch((error: unknown) => {
            reportError(error);
            setProblem('failed');
        });

        return () => {
            left = true;
            remove?.();
        };
    }, []);

    useEffect(() => {
        if (!problem) drawn?.library.hideLayers(drawn.map, opened.current, hidden);
    }, [hidden, drawn, problem]);

    useEffect(() => {
        if (!problem) drawn?.library.setBasemap(drawn.map, basemap);
    }, [basemap, drawn, problem]);

    useEffect(() => {
        if (!problem && version.kind === 'raster') drawn?.library.setOpacity(drawn.map, opacity);
    }, [opacity, drawn, problem]);

    // Compared as text, so that a page that asks again does not draw the same again.
    const styled = JSON.stringify(style);
    useEffect(() => {
        if (!problem && version.kind === 'vector') {
            drawn?.library.applyStyle(drawn.map, opened.current, JSON.parse(styled) as Style | null);
        }
    }, [styled, drawn, problem]);

    // A raster changes one step at a time, whatever changed.
    const asked = JSON.stringify([at, style, chosen ?? null]);
    useEffect(() => {
        if (!problem && version.kind === 'raster') {
            const next = { ...mapAt(opened.current, at), style: style ?? null };
            drawn?.library.drawLatest(drawn.map, next, chosen, () => setSettled(asked));
        }
    }, [asked, drawn, problem]);

    // Once a map is there and stays, its place goes into the address, so that a link shows the same.
    useEffect(() => {
        // The address of a map on another website is that website's to choose.
        if (!series || editing || embedded || playing || settled !== asked) return;
        const url = searchWith(window.location.href, at);
        if (url !== window.location.pathname + window.location.search + window.location.hash) {
            router.replace({ url, preserveState: true, preserveScroll: true });
        }
    }, [settled, playing]);

    const show = (next: MapAt) => {
        if (next.variable !== at.variable) {
            // The values chosen belong to the variable before.
            setChosen(undefined);
            onVariable?.(next.variable);
        }
        setAt(next);
    };

    if (problem) {
        const said = <Problem reason={problem} embedded={embedded} />;

        return filling ? <div className="grid h-full place-items-center p-6">{said}</div> : said;
    }

    const activeBasemap = basemapOf(basemap);
    const notes = version.kind === 'vector' && zoom !== undefined ? missingShapes(shownOf(version, hidden), zoom) : [];
    // What says what the map shows, and changes it.
    const below = (
        <>
            {series && (
                <TimeSlider
                    series={series}
                    at={at}
                    drawn={settled === asked}
                    playing={playing}
                    onPlaying={setPlaying}
                    onChange={show}
                />
            )}
            {!editing && !embedded && current.range && style?.type !== 'classes' && (
                <Colours
                    key={at.variable}
                    applied={
                        chosen ??
                        (style?.type === 'ramp'
                            ? { min: style.min, max: style.max, ramp: style.ramp }
                            : { ...current.range, ramp: 'viridis' })
                    }
                    withRamp={version.ramp}
                    narrow={filling}
                    onChange={setChosen}
                />
            )}
            {editing && style?.type === 'ramp' && (
                <Scale min={style.min} max={style.max} ramp={version.ramp ? style.ramp : null} />
            )}
            {embedded && current.range && style?.type !== 'classes' && (
                <Scale
                    {...(style?.type === 'ramp' ? style : current.range)}
                    ramp={version.ramp ? (style?.type === 'ramp' ? style.ramp : 'viridis') : null}
                />
            )}
            {style?.type === 'classes' && <ClassLegend classes={style.classes} />}
            {version.layers.length > 0 && (
                <LayerLegend
                    layers={version.layers}
                    style={style ?? null}
                    hidden={hidden}
                    onToggle={(name, shown) =>
                        setHidden((off) => (shown ? off.filter((other) => other !== name) : [...off, name]))
                    }
                />
            )}
            {notes.map((note) => (
                <Text key={note}>{note}</Text>
            ))}
        </>
    );

    if (filling) {
        const isEmpty = !series && !current.range && style?.type !== 'classes' && version.layers.length === 0;

        return (
            <div className="relative h-full">
                <div ref={element} role="region" aria-label={t('Map of the dataset')} className="size-full" />
                <BasemapControl
                    basemap={basemap}
                    onBasemap={setBasemap}
                    opacity={version.kind === 'raster' ? opacity : undefined}
                    onOpacity={version.kind === 'raster' ? setOpacity : undefined}
                    filling
                />
                {activeBasemap.attribution && (
                    <div className="map-attribution pointer-events-none absolute bottom-8 left-2 max-w-[calc(100%-5rem)] rounded bg-white/85 px-1.5 py-0.5 text-xs text-zinc-800 lg:right-2 lg:bottom-2 lg:left-auto dark:bg-zinc-900/85 dark:text-zinc-200">
                        {activeBasemap.attribution}
                    </div>
                )}
                {!beside && legendIn && createPortal(below, legendIn)}
                {beside && !isEmpty && (
                    <section
                        aria-label={t('Legend')}
                        // The keyboard can scroll a long one.
                        tabIndex={0}
                        className="absolute bottom-4 left-4 flex max-h-[55dvh] w-80 flex-col gap-4 overflow-y-auto rounded-xl bg-white p-4 shadow-lg dark:bg-zinc-800"
                    >
                        {below}
                    </section>
                )}
            </div>
        );
    }

    return (
        <div className={pinned ? 'contents' : `flex flex-col gap-4 ${embedded ? 'flex-1' : ''}`}>
            {/* A wrapper, because the library's own styles set the map's position, and win over ours. */}
            <div
                className={
                    pinned
                        ? 'pinned-map relative pin:sticky pin:top-0 pin:z-10'
                        : embedded
                          ? 'relative flex min-h-48 flex-1 flex-col'
                          : 'relative'
                }
            >
                <div
                    ref={element}
                    role="region"
                    aria-label={t('Map of the dataset')}
                    className={`${embedded ? 'flex-1' : 'h-[60dvh] min-h-72'} w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700 ${
                        // Tall enough for the map's own buttons.
                        pinned ? 'pin:h-56 pin:min-h-0' : ''
                    }`}
                />
                {!embedded && (
                    <BasemapControl
                        basemap={basemap}
                        onBasemap={setBasemap}
                        opacity={version.kind === 'raster' ? opacity : undefined}
                        onOpacity={version.kind === 'raster' ? setOpacity : undefined}
                    />
                )}
                {activeBasemap.attribution && (
                    <div className="pointer-events-none absolute right-2 bottom-2 rounded bg-white/85 px-1.5 py-0.5 text-xs text-zinc-800 dark:bg-zinc-900/85 dark:text-zinc-200">
                        {activeBasemap.attribution}
                    </div>
                )}
            </div>
            {below}
        </div>
    );
}

/** Why there is no map. */
function Problem({ reason, embedded }: { reason: Ended | 'failed'; embedded: boolean }) {
    if (reason === 'ended' && embedded) {
        return <Callout variant="warning" heading={t('This map is not shown to everyone any more')} />;
    }
    if (reason === 'ended') {
        return (
            <Callout variant="danger" heading={t('Your access to this dataset has ended')}>
                <Text>{t('If you have been signed out instead, sign in and open this page again.')}</Text>
            </Callout>
        );
    }
    if (reason === 'withdrawn') {
        return (
            <Callout variant="warning" heading={t('This file has just been withdrawn')}>
                <Text>{t('Open this page again to see when and why.')}</Text>
            </Callout>
        );
    }
    if (reason === 'two-step') {
        return <NeedsTwoStep />;
    }

    return <Callout variant="warning" heading={t('The map cannot be shown in this browser')} />;
}

/** A layer that is switched off has no shapes to miss. Its rows without coordinates are still worth knowing of. */
function shownOf(version: MapVersion, hidden: string[]): MapVersion {
    const layers = version.layers.map((layer) => (hidden.includes(layer.name) ? { ...layer, too_small: 0 } : layer));

    return { ...version, layers };
}

/** Which values the colours run between, and which colours those are. */
function Colours({
    applied,
    withRamp,
    narrow,
    onChange,
}: {
    applied: Look;
    withRamp: boolean;
    /** Over or beneath a map that fills the window, the fields open on request. */
    narrow: boolean;
    onChange: (look: Look) => void;
}) {
    const [fields, setFields] = useState(() => fieldsFor(applied));
    const [wrong, setWrong] = useState(false);

    const fieldsOfIt = (
        <>
            <div className={`grid grid-cols-2 items-end gap-3 ${narrow ? '' : 'sm:grid-cols-[1fr_1fr_1fr_auto]'}`}>
                <Input
                    type="number"
                    step="any"
                    label={t('Lowest value')}
                    value={fields.min}
                    onChange={(event) => setFields({ ...fields, min: event.target.value })}
                />
                <Input
                    type="number"
                    step="any"
                    label={t('Highest value')}
                    value={fields.max}
                    onChange={(event) => setFields({ ...fields, max: event.target.value })}
                />
                {withRamp && (
                    <Select
                        label={t('Colours')}
                        value={applied.ramp}
                        // New colours for the values on the map, whatever is being typed in the fields.
                        onValueChange={(ramp) => onChange({ ...applied, ramp: ramp as Ramp })}
                    >
                        {Object.entries(RAMPS).map(([value, { name }]) => (
                            <Select.Option key={value} value={value}>
                                {t(name)}
                            </Select.Option>
                        ))}
                    </Select>
                )}
                <Button type="submit">{t('Apply')}</Button>
            </div>
            {wrong && <Text role="alert">{t('The lowest value must be below the highest.')}</Text>}
        </>
    );

    return (
        <form
            className="flex flex-col gap-3"
            onSubmit={(event) => {
                event.preventDefault();
                const look = lookFrom(applied, fields);
                setWrong(!look);
                if (look) {
                    onChange(look);
                    // As they will be compared next time.
                    setFields(fieldsFor(look));
                }
            }}
        >
            {withRamp && (
                <div className="flex flex-col gap-1">
                    <div className="h-3 rounded" style={{ background: RAMPS[applied.ramp].gradient }} />
                    <div className="flex justify-between gap-3 text-xs tabular-nums text-zinc-500 dark:text-zinc-400">
                        <span>{applied.min}</span>
                        <span>{applied.max}</span>
                    </div>
                </div>
            )}
            {!withRamp && narrow && (
                <Text>{t('Values from :min to :max', { min: applied.min, max: applied.max })}</Text>
            )}
            {narrow ? (
                <details>
                    <summary className="flex min-h-8 cursor-pointer items-center text-sm font-medium text-zinc-800 underline dark:text-white">
                        {t('Change the colours')}
                    </summary>
                    <div className="mt-2 flex flex-col gap-3">{fieldsOfIt}</div>
                </details>
            ) : (
                fieldsOfIt
            )}
        </form>
    );
}

/** The legend of colours between two values, where no fields hold them. */
export function Scale({ min, max, ramp }: { min: number | string; max: number | string; ramp: Ramp | null }) {
    return (
        <div>
            {ramp && <div className="h-3 rounded" style={{ background: RAMPS[ramp].gradient }} />}
            <div className="flex justify-between gap-3">
                <Text>{min}</Text>
                <Text>{max}</Text>
            </div>
        </div>
    );
}

/** Floating basemap switcher (and raster opacity slider) in the top-left corner of the map. */
function BasemapControl({
    basemap,
    onBasemap,
    opacity,
    onOpacity,
    filling = false,
}: {
    basemap: BasemapId;
    onBasemap: (next: BasemapId) => void;
    opacity?: number;
    onOpacity?: (next: number) => void;
    /** On a phone the button of the menu then has the corner. */
    filling?: boolean;
}) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    const opacityId = useId();
    const active = basemapOf(basemap);

    useEffect(() => {
        if (!open) return;
        const onPointerDown = (event: PointerEvent) => {
            if (box.current && !box.current.contains(event.target as Node)) setOpen(false);
        };
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key === 'Escape') setOpen(false);
        };
        document.addEventListener('pointerdown', onPointerDown);
        document.addEventListener('keydown', onKeyDown);

        return () => {
            document.removeEventListener('pointerdown', onPointerDown);
            document.removeEventListener('keydown', onKeyDown);
        };
    }, [open]);

    const localBasemaps = BASEMAPS.filter((entry) => !entry.external);
    const externalBasemaps = BASEMAPS.filter((entry) => entry.external);

    const renderOption = (entry: (typeof BASEMAPS)[number]) => {
        const selected = entry.id === basemap;

        return (
            <button
                key={entry.id}
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => onBasemap(entry.id)}
                className={`flex items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors ${
                    selected
                        ? 'bg-zinc-900 font-medium text-white dark:bg-white dark:text-zinc-900'
                        : 'text-zinc-800 hover:bg-zinc-100 dark:text-zinc-100 dark:hover:bg-zinc-800'
                }`}
            >
                <span className="flex min-w-0 items-baseline gap-1.5">
                    <span>{t(entry.name)}</span>
                    {entry.detail && (
                        <span
                            className={`text-[11px] font-normal ${
                                selected ? 'text-zinc-300 dark:text-zinc-600' : 'text-zinc-500 dark:text-zinc-400'
                            }`}
                        >
                            {t(entry.detail)}
                        </span>
                    )}
                </span>
                {selected && (
                    <svg
                        aria-hidden="true"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2"
                        className="size-3.5 shrink-0"
                    >
                        <path d="M3.5 8.5 6.5 11.5 12.5 4.5" strokeLinecap="round" strokeLinejoin="round" />
                    </svg>
                )}
            </button>
        );
    };

    return (
        <div ref={box} className={`absolute z-10 ${filling ? 'top-17 left-3 lg:top-4 lg:left-4' : 'top-2.5 left-2.5'}`}>
            <button
                type="button"
                title={t('Change basemap')}
                aria-label={t('Change basemap')}
                aria-expanded={open}
                aria-haspopup="true"
                onClick={() => setOpen((was) => !was)}
                className={`${filling ? 'min-h-11 rounded-lg px-3 shadow-md' : 'min-h-8 rounded px-2.5'} flex items-center gap-1.5 bg-white/95 py-1 text-xs font-medium text-zinc-800 shadow-sm ring-1 ring-black/15 hover:bg-white dark:bg-zinc-900/95 dark:text-zinc-100 dark:ring-white/15 dark:hover:bg-zinc-900`}
            >
                <svg
                    aria-hidden="true"
                    viewBox="0 0 20 20"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="1.6"
                    className="size-4 shrink-0"
                >
                    <path d="M10 3 2.5 7 10 11l7.5-4L10 3Z" strokeLinejoin="round" />
                    <path d="M2.5 10.5 10 14.5l7.5-4" strokeLinecap="round" strokeLinejoin="round" />
                    <path d="M2.5 14 10 18l7.5-4" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
                <span>{t(active.name)}</span>
            </button>
            {open && (
                <div
                    // On a phone the page lies over the lower part of the map, so it scrolls above that.
                    className={`mt-1.5 flex w-60 flex-col gap-2 rounded-md bg-white/95 p-2 shadow-lg ring-1 ring-black/15 backdrop-blur-sm dark:bg-zinc-900/95 dark:ring-white/15 ${filling ? 'overflow-y-auto max-lg:max-h-[calc(max(62svh,18rem)-9.5rem)]' : ''}`}
                >
                    <div role="radiogroup" aria-label={t('Basemap')} className="flex flex-col gap-2">
                        <div className="flex flex-col gap-0.5">
                            <span className="px-2 pb-0.5 text-[11px] font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">
                                {t('Built-in (private)')}
                            </span>
                            {localBasemaps.map(renderOption)}
                        </div>
                        <div className="flex flex-col gap-0.5 border-t border-zinc-200 pt-2 dark:border-zinc-700">
                            <span className="px-2 pb-0.5 text-[11px] font-medium tracking-wide text-zinc-500 uppercase dark:text-zinc-400">
                                {t('External maps')}
                            </span>
                            {externalBasemaps.map(renderOption)}
                        </div>
                    </div>
                    {active.external && (
                        <p className="border-t border-zinc-200 pt-2 text-[11px] leading-snug text-zinc-600 dark:border-zinc-700 dark:text-zinc-400">
                            {t('External basemaps send the visible map area to the tile provider.')}
                        </p>
                    )}
                    {opacity !== undefined && onOpacity && (
                        <div className="flex flex-col gap-1 border-t border-zinc-200 pt-2 dark:border-zinc-700">
                            <div className="flex items-center justify-between text-xs font-medium text-zinc-800 dark:text-zinc-100">
                                <label htmlFor={opacityId}>{t('Layer opacity')}</label>
                                <span className="tabular-nums text-zinc-500 dark:text-zinc-400">
                                    {Math.round(opacity * 100)}%
                                </span>
                            </div>
                            <input
                                id={opacityId}
                                type="range"
                                min={0}
                                max={100}
                                step={5}
                                value={Math.round(opacity * 100)}
                                onChange={(event) => onOpacity(Number(event.target.value) / 100)}
                                className="h-6 w-full cursor-pointer accent-zinc-900 dark:accent-white"
                            />
                        </div>
                    )}
                </div>
            )}
        </div>
    );
}
