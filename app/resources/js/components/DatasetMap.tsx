import { Button, Callout, Input, Select, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';

import { ClassLegend, LayerLegend } from '@/components/MapLegend';
import NeedsTwoStep from '@/components/NeedsTwoStep';
import TimeSlider from '@/components/TimeSlider';
import { BASEMAPS, type BasemapId, basemapOf, DEFAULT_BASEMAP } from '@/lib/basemaps';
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
    /** Gets the map once it is made. */
    onMap?: (map: Awaited<ReturnType<Loaded['createDatasetMap']>>) => void;
};

/** Give it the version's id as its `key`, so that another version starts afresh. */
export default function DatasetMap({ version, preview, pinned = false, onVariable, onMap }: DatasetMapProps) {
    const editing = preview !== undefined;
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
    const opacityId = useId();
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
        if (!series || editing || playing || settled !== asked) return;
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

    if (problem === 'ended') {
        return (
            <Callout variant="danger" heading={t('Your access to this dataset has ended')}>
                <Text>{t('If you have been signed out instead, sign in and open this page again.')}</Text>
            </Callout>
        );
    }
    if (problem === 'withdrawn') {
        return (
            <Callout variant="warning" heading={t('This file has just been withdrawn')}>
                <Text>{t('Open this page again to see when and why.')}</Text>
            </Callout>
        );
    }
    if (problem === 'two-step') {
        return <NeedsTwoStep />;
    }
    if (problem === 'failed') {
        return <Callout variant="warning" heading={t('The map cannot be shown in this browser')} />;
    }

    const activeBasemap = basemapOf(basemap);

    return (
        <div className={pinned ? 'contents' : 'flex flex-col gap-4'}>
            {/* A wrapper, because the library's own styles set the map's position, and win over ours. */}
            <div className={pinned ? 'pinned-map relative pin:sticky pin:top-0 pin:z-10' : 'relative'}>
                <div
                    ref={element}
                    role="region"
                    aria-label={t('Map of the dataset')}
                    className={`h-[60dvh] min-h-72 w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700 ${
                        // Tall enough for the map's own buttons.
                        pinned ? 'pin:h-56 pin:min-h-0' : ''
                    }`}
                />
                {activeBasemap.attribution && (
                    <div className="pointer-events-none absolute right-2 bottom-2 rounded bg-white/85 px-1.5 py-0.5 text-xs text-zinc-800 dark:bg-zinc-900/85 dark:text-zinc-200">
                        {activeBasemap.attribution}
                    </div>
                )}
            </div>
            <div className="flex flex-col gap-2">
                <div className="grid grid-cols-1 items-end gap-3 sm:grid-cols-[minmax(0,16rem)_minmax(0,16rem)]">
                    <Select
                        label={t('Basemap')}
                        value={basemap}
                        onValueChange={(next) => setBasemap(next as BasemapId)}
                    >
                        {BASEMAPS.map((entry) => (
                            <Select.Option key={entry.id} value={entry.id}>
                                {t(entry.name)}
                            </Select.Option>
                        ))}
                    </Select>
                    {version.kind === 'raster' && (
                        <div className="flex flex-col gap-1.5">
                            <div className="flex items-center justify-between gap-2 text-sm font-medium text-zinc-800 dark:text-white">
                                <label htmlFor={opacityId}>{t('Opacity')}</label>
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
                                onChange={(event) => setOpacity(Number(event.target.value) / 100)}
                                className="h-10 w-full cursor-pointer accent-zinc-900 dark:accent-white"
                            />
                        </div>
                    )}
                </div>
                {activeBasemap.external && (
                    <Text className="text-xs">
                        {t('External basemaps send the visible map area to the tile provider.')}
                    </Text>
                )}
            </div>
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
            {!editing && current.range && style?.type !== 'classes' && (
                <Colours
                    key={at.variable}
                    applied={
                        chosen ??
                        (style?.type === 'ramp'
                            ? { min: style.min, max: style.max, ramp: style.ramp }
                            : { ...current.range, ramp: 'viridis' })
                    }
                    withRamp={version.ramp}
                    onChange={setChosen}
                />
            )}
            {editing && style?.type === 'ramp' && (
                <Scale min={style.min} max={style.max} ramp={version.ramp ? style.ramp : null} />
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
            {version.kind === 'vector' &&
                zoom !== undefined &&
                missingShapes(shownOf(version, hidden), zoom).map((note) => <Text key={note}>{note}</Text>)}
        </div>
    );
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
    onChange,
}: {
    applied: Look;
    withRamp: boolean;
    onChange: (look: Look) => void;
}) {
    const [fields, setFields] = useState(() => fieldsFor(applied));
    const [wrong, setWrong] = useState(false);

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
            {withRamp && <div className="h-3 rounded" style={{ background: RAMPS[applied.ramp].gradient }} />}
            <div className="grid grid-cols-2 items-end gap-3 sm:grid-cols-[1fr_1fr_1fr_auto]">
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
        </form>
    );
}

/** The legend of a preview, which has no fields for its values. */
function Scale({ min, max, ramp }: { min: number; max: number; ramp: Ramp | null }) {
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
