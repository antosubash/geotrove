/** Where the author of a map puts its datasets together. It saves what they do as they go. */

import { Button, Callout, Input, Text, Textarea } from '@fluxui-dev/react';
import { Head, router } from '@inertiajs/react';
import { type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from 'react';

import AddDataset from '@/components/AddDataset';
import EditorLayers from '@/components/EditorLayers';
import PresentationMap, { type DrawnMap } from '@/components/PresentationMap';
import { csrfToken } from '@/lib/csrf';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { createSaver, layerFor, viewOf, type Answer, type Draft } from '@/lib/map-draft';
import { mapLayers, type Source } from '@/lib/presentation';
import { useAskBeforeLeaving } from '@/lib/use-ask-before-leaving';
import { useLatestReload } from '@/lib/use-latest-reload';

/** As the server has it. */
const MOST_LAYERS = 10;

type MapEditorProps = {
    id: string;
    revision: number;
    content: Draft;
    /** The datasets of its layers that the author may open. */
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** Only after the page asked for them. */
    choices?: Source[];
    /** What goes below the title, and what the author can do with the whole draft. */
    heading: ReactNode;
    actions: (saved: boolean) => ReactNode;
};

async function send(id: string, content: Draft, revision: number): Promise<Answer> {
    const response = await fetch(`/presentations/${id}/draft`, {
        method: 'PUT',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-XSRF-TOKEN': csrfToken(),
        },
        body: JSON.stringify({ revision, content }),
    });
    if (response.ok) {
        const stored = (await response.json()) as { revision: number; content: Draft };

        return { kind: 'saved', ...stored };
    }
    if (response.status === 409) return { kind: 'changed' };
    // Trying again would not help: the next change does, once the author has signed in again.
    if ([401, 403, 404, 419].includes(response.status)) {
        const lost = t(
            'Your changes cannot be saved. You may be signed out, or the draft is gone. Sign in again in another tab, then change something here.',
        );

        return { kind: 'refused', errors: { draft: lost } };
    }
    if (response.status === 422) {
        const { errors } = (await response.json()) as { errors: Record<string, string[]> };

        return {
            kind: 'refused',
            errors: Object.fromEntries(Object.entries(errors).map(([field, all]) => [field, all[0]])),
        };
    }
    // A gateway gave up, and the server may still store it.
    if ([502, 503, 504].includes(response.status)) throw new Error(`No answer to saving: ${response.status}`);

    return { kind: 'failed' };
}

export default function MapEditor(props: MapEditorProps) {
    const { id, maps, sources, choices, heading, actions } = props;
    const [saver] = useState(() =>
        createSaver({
            content: props.content,
            revision: props.revision,
            send: (content, revision) => send(id, content, revision),
            // Keeps what Back shows later as it is stored, with the revision that the next change needs.
            onSaved: (content, revision) =>
                router.replace({
                    preserveScroll: true,
                    preserveState: true,
                    props: (current) => ({
                        ...current,
                        content,
                        presentation: { ...(current.presentation as object), revision },
                    }),
                }),
        }),
    );
    const { content, state, errors } = useSyncExternalStore(saver.subscribe, saver.get, saver.get);
    const stopAsking = useAskBeforeLeaving(
        state !== 'saved',
        t('Your last changes are not saved yet. Leave the page anyway?'),
    );
    useEffect(() => {
        saver.start();
        window.addEventListener('online', saver.flush);

        return () => {
            saver.stop();
            window.removeEventListener('online', saver.flush);
        };
    }, [saver]);

    // Datasets that were added since the page came, which the map does not have yet.
    const [added, setAdded] = useState<Source[]>([]);
    const known = [...sources, ...added.filter((one) => !sources.some((s) => s.version_id === one.version_id))];
    const reload = useLatestReload();
    // Asked again after each save while one is missing, so that a lost request or a removed and added layer comes back.
    const missing = content.layers.map((layer) => layer.version_id).filter((version) => !maps[version]);
    useEffect(() => {
        if (state === 'saved' && missing.length > 0) reload({ only: ['sources', 'maps'] });
    }, [state, missing.join()]);

    const map = useRef<DrawnMap>(undefined);
    const [ready, setReady] = useState(false);
    // A new dataset is brought into view, once the map has it.
    const [show, setShow] = useState<string>();
    useEffect(() => {
        const found = show ? maps[show] : undefined;
        if (!found || !map.current) return;
        const [west, south, east, north] = found.bounds;
        map.current.fitBounds(
            [
                [west, south],
                [east, north],
            ],
            { padding: 24, maxZoom: Math.max(4, found.maxzoom) },
        );
        setShow(undefined);
    }, [show, maps, ready]);

    const layers = content.layers.map((layer) => ({ ...layer, id: saver.key(layer.id) }));
    const [ended, setEnded] = useState<string[]>([]);

    return (
        <>
            <Head title={content.title} />
            {heading}

            {state === 'changed' && (
                <Callout variant="danger" role="alert">
                    <Text>
                        {t(
                            'This draft has been changed elsewhere since you opened it. Load it again before you go on.',
                        )}
                    </Text>
                    <Button
                        className="mt-3"
                        onClick={() => {
                            stopAsking();
                            window.location.reload();
                        }}
                    >
                        {t('Load it again')}
                    </Button>
                </Callout>
            )}
            <Input
                label={t('Title')}
                value={content.title}
                maxLength={255}
                required
                onChange={(event) => saver.change((draft) => ({ ...draft, title: event.target.value }))}
            />
            <Textarea
                label={t('Text')}
                description={t('Shown above the map. It may have headings, bold, italics, lists and links.')}
                rows={4}
                maxLength={10000}
                value={content.summary}
                onChange={(event) => saver.change((draft) => ({ ...draft, summary: event.target.value }))}
            />

            <PresentationMap
                layers={mapLayers(layers, maps, known).filter((layer) => !ended.includes(layer.id))}
                view={content.view}
                onMap={(drawn) => {
                    map.current = drawn;
                    setReady(true);
                }}
                onLayerEnded={(layer) => setEnded((all) => [...all, layer])}
            />
            <div className="flex flex-wrap items-center gap-3">
                <Button
                    disabled={!ready}
                    onClick={() => {
                        const bounds = map.current!.getBounds();
                        const view = viewOf([bounds.getWest(), bounds.getSouth(), bounds.getEast(), bounds.getNorth()]);
                        saver.change((draft) => ({ ...draft, view }));
                    }}
                >
                    {t('Open the map with this view')}
                </Button>
                {content.view && (
                    <Button variant="ghost" onClick={() => saver.change((draft) => ({ ...draft, view: null }))}>
                        {t('Open with all datasets')}
                    </Button>
                )}
                <Text>
                    {content.view
                        ? t('The map opens with the view that you chose.')
                        : t('The map opens with all its datasets.')}
                </Text>
            </div>

            <EditorLayers
                layers={content.layers}
                sources={known}
                maps={maps}
                keyOf={saver.key}
                onChange={(update) => saver.change((draft) => ({ ...draft, layers: update(draft.layers) }))}
            />
            {content.layers.length >= MOST_LAYERS ? (
                <Text>{t('A map has at most :most datasets.', { most: MOST_LAYERS })}</Text>
            ) : (
                <AddDataset
                    choices={choices}
                    onAdd={(source) => {
                        setAdded((all) => [...all, source]);
                        setShow(source.version_id);
                        saver.change((draft) => ({ ...draft, layers: [...draft.layers, layerFor(source)] }));
                    }}
                />
            )}

            {/* At the foot of the screen, wherever in the editor the author is. */}
            <div className="sticky bottom-0 z-10 flex flex-col gap-2 bg-white py-2 dark:bg-zinc-800">
                {errors.length > 0 && (
                    <Callout variant="warning" role="alert">
                        {errors.map((error) => (
                            <Text key={error}>{error}</Text>
                        ))}
                    </Callout>
                )}
                <Text role="status">
                    {state === 'saved' && t('All changes are saved.')}
                    {state === 'saving' && t('Saving…')}
                    {state === 'retrying' && t('Not saved yet. Trying again.')}
                    {(state === 'refused' || state === 'changed') && t('Not saved.')}
                </Text>
            </div>

            {actions(state === 'saved')}
        </>
    );
}
