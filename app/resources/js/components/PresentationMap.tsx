/** The datasets of a map, a story or a dashboard on one map. */

import { Callout, Text } from '@fluxui-dev/react';
import { useEffect, useRef, useState } from 'react';

import NeedsTwoStep from '@/components/NeedsTwoStep';
import { clearOf } from '@/lib/clear-of';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';

type Loaded = typeof import('@/lib/dataset-map');

type PresentationMapProps = {
    /** From bottom to top. */
    layers: MapLayer[];
    /** West, south, east and north of what the map opens with. Without it, all layers. */
    view: MapVersion['bounds'] | null;
    /** The tiles of a layer were refused, and it is off the map. */
    onLayerEnded: (id: string) => void;
    /** Hears the zoom level of the map. */
    onZoom?: (zoom: number) => void;
    /** Gets the map once it is there, for a page that also steers it. */
    onMap?: (map: DrawnMap) => void;
    /** How tall the map is, where a page has its own need. */
    height?: string;
    /** The map of a page that it fills. */
    filling?: boolean;
    /** The map reaches the edges of a tile, which has a frame of its own. */
    frameless?: boolean;
    /** For a second map on a page, which needs names of its own: of the map, and of what is moved in it. */
    names?: [string, string];
};

export type DrawnMap = Awaited<ReturnType<Loaded['createLayeredMap']>>;

export default function PresentationMap(props: PresentationMapProps) {
    const {
        layers,
        view,
        onLayerEnded,
        onZoom,
        onMap,
        height = 'h-[60dvh] min-h-72',
        filling,
        frameless,
        names,
    } = props;
    const element = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<{ library: Loaded; map: DrawnMap }>();
    const [problem, setProblem] = useState<'two-step' | 'failed' | null>(null);
    // The layers as they are when the library has arrived.
    const latest = useRef(layers);
    latest.current = layers;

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
            const map = await library.createLayeredMap(element.current, latest.current, {
                view: view ?? undefined,
                clear: filling ? clearOf(element.current) : undefined,
                // Only two-step sign-in ends the whole map.
                onEnded: () => {
                    removed = true;
                    setProblem('two-step');
                },
                onLayerEnded,
            });
            remove = () => {
                if (!removed) map.remove();
            };
            if (left) {
                remove();
                return;
            }
            map.on('zoomend', () => onZoom?.(map.getZoom()));
            onZoom?.(map.getZoom());
            if (names) map.getCanvas().setAttribute('aria-label', names[1]);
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

    // Compared as text, so that a page that asks again does not draw the same again.
    const asked = JSON.stringify(layers);
    useEffect(() => {
        if (!problem) drawn?.library.setLayers(drawn.map, latest.current);
    }, [asked, drawn, problem]);

    if (problem) {
        const said =
            problem === 'two-step' ? (
                <NeedsTwoStep />
            ) : (
                <Callout variant="warning">
                    <Text>{t('The map cannot be shown in this browser')}</Text>
                </Callout>
            );

        if (filling) return <div className="grid h-full place-items-center p-6">{said}</div>;

        return frameless ? <div className="p-4 sm:p-5">{said}</div> : said;
    }

    return (
        // A wrapper, because the library's own styles set the map's position, and win over ours.
        <div className={filling ? 'h-full' : ''}>
            <div
                ref={element}
                role="region"
                aria-label={names?.[0] ?? t('Map of the datasets')}
                className={
                    filling
                        ? 'size-full'
                        : `${height} w-full ${frameless ? '' : 'overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700'}`
                }
            />
        </div>
    );
}
