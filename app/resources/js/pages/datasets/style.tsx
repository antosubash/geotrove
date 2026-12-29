import { Button, Callout, Heading, Separator, Text } from '@fluxui-dev/react';
import { Head, router } from '@inertiajs/react';
import type { Map } from 'maplibre-gl';
import { useRef, useState } from 'react';

import DatasetMap from '@/components/DatasetMap';
import { t } from '@/lib/i18n';
import LayerStyleFields from '@/components/LayerStyleFields';
import RasterStyleFields from '@/components/RasterStyleFields';
import AppLayout from '@/layouts/AppLayout';
import { mapAt, namedErrors, seriesPayload } from '@/lib/series';
import type { MapVersion } from '@/lib/dataset-map';
import { columnValues, draftFrom, payloadFrom, previewOf, type Draft } from '@/lib/style';
import { useAskBeforeLeaving } from '@/lib/use-ask-before-leaving';

interface Props {
    dataset: { id: string; title: string };
    map: MapVersion;
    own_style: boolean;
    /** What the saved style of an earlier file names that this one does not have. */
    dropped: string[];
    /** The file could not be read just now, so its colour controls are not known. */
    unread: boolean;
}

export default function StylePage(props: Props) {
    const { dataset, map } = props;
    return (
        <AppLayout>
            <Head title={t('Map style of :title', { title: dataset.title })} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Map style')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {t('Everyone who may open “:title” sees the saved style first.', { title: dataset.title })}
                    </Text>
                </div>
                <Editor key={`${map.version_id}${props.unread}`} {...props} />
            </div>
        </AppLayout>
    );
}

function Editor({ dataset, map, own_style, dropped, unread }: Props) {
    // A NetCDF file has a style for each variable, and the fields are those of the one on the map.
    const [variable, setVariable] = useState(0);
    const [drafts, setDrafts] = useState<ReadonlyMap<number, Draft>>(new globalThis.Map());
    const shown = mapAt(map, { variable, step: 0 });
    const draft = drafts.get(variable) ?? draftFrom(shown);
    const [errors, setErrors] = useState<string[]>([]);
    const [saving, setSaving] = useState(false);
    const [saved, setSaved] = useState(false);
    // Counted, so that a change made while a save is under way is not called saved.
    const edits = useRef(0);
    const [unsaved, setUnsaved] = useState(false);
    const stopAsking = useAskBeforeLeaving(unsaved, t('Your changes to the style are not saved. Leave without them?'));
    const drawn = useRef<Map>(undefined);
    const url = `/versions/${map.version_id}/style`;
    const change = (part: Partial<Draft>) => {
        setDrafts(new globalThis.Map(drafts).set(variable, { ...draft, ...part }));
        edits.current += 1;
        setSaved(false);
        setUnsaved(true);
    };
    const editable = map.kind === 'vector' || map.range !== null || map.classes;

    const save = () => {
        setErrors([]);
        setSaving(true);
        const sent = edits.current;
        // Only what was changed: an untouched variable keeps its own colours, which may not make a style.
        const changed = new globalThis.Map([...drafts].map(([index, fields]) => [index, payloadFrom(fields)]));
        let series = map.series ? seriesPayload(map, changed) : null;
        // With nothing changed and nothing saved, what is on the map is what is meant.
        if (series?.variables.length === 0) {
            series = seriesPayload(map, changed.set(variable, payloadFrom(draft)));
        }
        // The interfaces of a saved style have no index signature, which Inertia's type asks for.
        const body = series ?? payloadFrom(draft);
        router.put(url, body as Parameters<typeof router.put>[1], {
            preserveScroll: true,
            onSuccess: () => {
                setSaved(sent === edits.current);
                setUnsaved(sent !== edits.current);
            },
            onError: (found) => setErrors(namedErrors(found, series?.variables ?? [], map.series ?? [])),
            // Also after a failure that is no refusal, or the button would stay off.
            onFinish: () => setSaving(false),
        });
    };
    const remove = () =>
        router.delete(url, {
            preserveScroll: true,
            // Starts again from what is saved now.
            onSuccess: () => {
                stopAsking();
                // So that a change made if the page fails to start anew is asked about again.
                setUnsaved(false);
                router.visit(url, { preserveState: false });
            },
        });

    const valuesInView = (layer: string) => (column: string) =>
        columnValues(drawn.current?.querySourceFeatures('data', { sourceLayer: layer }) ?? [], column);

    return (
        <>
            <DatasetMap
                pinned
                version={map}
                preview={previewOf(draft, shown)}
                onVariable={setVariable}
                onMap={(made) => {
                    drawn.current = made;
                }}
            />

            {dropped.length > 0 && (
                <Callout variant="warning" heading={t('Part of the earlier style does not fit this file')}>
                    {dropped.map((note) => (
                        <Text key={note} className="wrap-anywhere">
                            {note}
                        </Text>
                    ))}
                </Callout>
            )}
            {unread && (
                <Callout variant="warning" heading={t('The file cannot be read right now')}>
                    <Text>{t('Its colours can be changed once it can. Try this page again in a moment.')}</Text>
                </Callout>
            )}
            {!editable && !unread && (
                <Text>{t('This file is drawn in its own colours, so there is nothing to change.')}</Text>
            )}

            {draft.kind !== 'vector' && editable && <RasterStyleFields map={map} draft={draft} onChange={change} />}

            {draft.kind === 'vector' &&
                draft.layers.map((layer, index) => (
                    <div key={layer.layer} className="flex flex-col gap-6">
                        <Separator />
                        <LayerStyleFields
                            layer={map.layers[index]!}
                            draft={layer}
                            valuesInView={valuesInView(layer.layer)}
                            onChange={(changed) =>
                                change({
                                    layers: draft.layers.map((other, place) => (place === index ? changed : other)),
                                })
                            }
                        />
                    </div>
                ))}

            {errors.length > 0 && (
                <Callout variant="danger" heading={t('The style was not saved')}>
                    {errors.map((error) => (
                        <Text key={error} className="wrap-anywhere">
                            {error}
                        </Text>
                    ))}
                </Callout>
            )}

            <div className="flex flex-wrap items-center gap-3">
                {editable && (
                    <Button variant="primary" onClick={save} disabled={saving}>
                        {t('Save as default view')}
                    </Button>
                )}
                {own_style && <Button onClick={remove}>{t('Remove saved style')}</Button>}
                <Button href={`/datasets/${dataset.id}`} variant="ghost">
                    {t('Back to the dataset')}
                </Button>
                {saved && <Text role="status">{t('Saved.')}</Text>}
            </div>
        </>
    );
}
