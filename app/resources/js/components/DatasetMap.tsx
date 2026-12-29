import { Button, Callout, Input, Select, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { ClassLegend, LayerLegend } from '@/components/MapLegend';
import NeedsTwoStep from '@/components/NeedsTwoStep';
import TimeSlider from '@/components/TimeSlider';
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
    /** Gets the map once it is made. */
    onMap?: (map: Awaited<ReturnType<Loaded['createDatasetMap']>>) => void;
};

/** Give it the version's id as its `key`, so that another version starts afresh. */
export default function DatasetMap({
    version,
    preview,
    pinned = false,
    embedded = false,
    onVariable,
    onMap,
}: DatasetMapProps) {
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

    if (problem === 'ended' && embedded) {
        return <Callout variant="warning" heading={t('This map is not shown to everyone any more')} />;
    }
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

    return (
        <div className={pinned ? 'contents' : `flex flex-col gap-4 ${embedded ? 'flex-1' : ''}`}>
            {/* A wrapper, because the library's own styles set the map's position, and win over ours. */}
            <div
                className={
                    pinned
                        ? 'pinned-map pin:sticky pin:top-0 pin:z-10'
                        : embedded
                          ? 'relative min-h-48 flex-1'
                          : undefined
                }
            >
                <div
                    ref={element}
                    role="region"
                    aria-label={t('Map of the dataset')}
                    className={`${embedded ? '!absolute inset-0' : 'h-[60dvh] min-h-72'} w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700 ${
                        // Tall enough for the map's own buttons.
                        pinned ? 'pin:h-56 pin:min-h-0' : ''
                    }`}
                />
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
