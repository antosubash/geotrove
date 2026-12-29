/** Where the author of a dashboard puts its tiles together. It saves what they do as they go. */

import { Button, Card, Heading, Input, Radio, Text, Textarea } from '@fluxui-dev/react';
import { Bars2Icon, ChevronDownIcon, ChevronUpIcon, TrashIcon } from '@heroicons/react/16/solid';
import { Head } from '@inertiajs/react';
import { type ReactNode, useEffect, useState } from 'react';

import AddDataset from '@/components/AddDataset';
import ChartEditor from '@/components/ChartEditor';
import DraftMap from '@/components/DraftMap';
import { DraftChanged, DraftStatus, DraftTexts } from '@/components/DraftParts';
import { freshQuestion, type TableLayer } from '@/lib/chart-editor';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { moved, newId, type ContentTile, type Draft } from '@/lib/map-draft';
import { whyMissing, type Source } from '@/lib/presentation';
import { useDraft } from '@/lib/use-draft';
import { useLatestReload } from '@/lib/use-latest-reload';

/** As the server has it. */
const MOST_TILES = 12;

type DashboardEditorProps = {
    id: string;
    revision: number;
    content: Draft;
    /** The datasets of the draft that the author may open. */
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** Only after the page asked for them. */
    choices?: Source[];
    tables: Record<string, TableLayer[]>;
    tableChoices?: Source[];
    heading: ReactNode;
    actions: (saved: boolean) => ReactNode;
};

const newTile = (type: ContentTile['type']): ContentTile => ({
    id: newId(),
    type,
    title: null,
    width: type === 'number' ? 'half' : 'full',
    text: '',
    chart: null,
});

export default function DashboardEditor(props: DashboardEditorProps) {
    const { id, sources, maps, choices, tables, tableChoices, heading, actions } = props;
    const { content, state, errors, change, key, stopAsking } = useDraft(id, props.revision, props.content);
    const tiles = content.tiles ?? [];
    const [dragged, setDragged] = useState<number>();

    // Datasets of new charts, which the page does not know yet.
    const [added, setAdded] = useState<Source[]>([]);
    const known = [...sources, ...added.filter((one) => !sources.some((s) => s.version_id === one.version_id))];
    const reload = useLatestReload();
    const missing = tiles.flatMap(({ chart }) => (chart && !tables[chart.version_id] ? [chart.version_id] : []));
    useEffect(() => {
        if (state === 'saved' && missing.length > 0) reload({ only: ['sources', 'tables'] });
    }, [state, missing.join()]);

    const setTiles = (update: (tiles: ContentTile[]) => ContentTile[]) =>
        change((draft) => ({ ...draft, tiles: update(draft.tiles ?? []) }));
    const set = (tile: string, changed: Partial<ContentTile>) =>
        setTiles((all) => all.map((one) => (key(one.id) === tile ? { ...one, ...changed } : one)));
    const remove = (tile: ContentTile) =>
        change((draft) => ({
            ...draft,
            tiles: (draft.tiles ?? []).filter((one) => key(one.id) !== key(tile.id)),
            // The layers belong to the map. Without it, readers would still be told of their datasets.
            ...(tile.type === 'map' && { layers: [], view: null }),
        }));
    const full = tiles.length >= MOST_TILES;

    return (
        <>
            <Head title={content.title} />
            {heading}

            <DraftChanged state={state} stopAsking={stopAsking} />
            <DraftTexts
                title={content.title}
                summary={content.summary}
                description={t('Shown above the tiles. It may have headings, bold, italics, lists and links.')}
                onChange={(text) => change((draft) => ({ ...draft, ...text }))}
            />

            <section className="flex flex-col gap-3">
                <Heading size="lg" level={2}>
                    {t('Tiles')}
                </Heading>
                {tiles.length === 0 && <Text>{t('The dashboard has no tile yet.')}</Text>}
                <ul className="flex flex-col gap-3" aria-label={t('Tiles')}>
                    {tiles.map((tile, index) => {
                        const tileKey = key(tile.id);
                        const source = known.find((one) => one.version_id === tile.chart?.version_id);
                        const kind =
                            tile.type === 'map' ? t('Map') : tile.type === 'text' ? t('Text') : t('Number or chart');
                        const name = tile.title || (tile.chart && source?.title) || kind;

                        return (
                            <li
                                key={tileKey}
                                onDragOver={(event) => dragged !== undefined && event.preventDefault()}
                                onDrop={(event) => {
                                    event.preventDefault();
                                    if (dragged !== undefined) setTiles((all) => moved(all, dragged, index));
                                    setDragged(undefined);
                                }}
                            >
                                <Card size="sm" className="flex min-w-0 flex-col gap-4">
                                    <div className="flex items-center gap-2">
                                        {/* For a mouse. Fingers and keys have the arrows. */}
                                        <span
                                            aria-hidden="true"
                                            draggable
                                            onDragStart={(event) => {
                                                event.dataTransfer.setData('text/plain', name);
                                                setDragged(index);
                                            }}
                                            onDragEnd={() => setDragged(undefined)}
                                            className="hidden cursor-grab p-1 text-zinc-400 pointer-fine:block"
                                        >
                                            <Bars2Icon className="size-4" />
                                        </span>
                                        <Heading level={3} className="min-w-0 flex-1 wrap-anywhere">
                                            {name}
                                        </Heading>
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={ChevronUpIcon}
                                            aria-label={t('Move :title up', { title: name })}
                                            disabled={index === 0}
                                            onClick={() => setTiles((all) => moved(all, index, index - 1))}
                                        />
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={ChevronDownIcon}
                                            aria-label={t('Move :title down', { title: name })}
                                            disabled={index === tiles.length - 1}
                                            onClick={() => setTiles((all) => moved(all, index, index + 1))}
                                        />
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            icon={TrashIcon}
                                            aria-label={t('Remove :title', { title: name })}
                                            onClick={() => remove(tile)}
                                        />
                                    </div>
                                    <Input
                                        label={t('Heading of the tile')}
                                        maxLength={255}
                                        value={tile.title ?? ''}
                                        onChange={(event) => set(tileKey, { title: event.target.value || null })}
                                    />
                                    <Radio.Group
                                        label={t('Width on a wide screen')}
                                        variant="segmented"
                                        value={tile.width}
                                        onValueChange={(width) =>
                                            set(tileKey, { width: width as ContentTile['width'] })
                                        }
                                    >
                                        <Radio value="half" label={t('Half')} />
                                        <Radio value="full" label={t('Full')} />
                                    </Radio.Group>

                                    {tile.type === 'text' && (
                                        <Textarea
                                            label={t('Text')}
                                            rows={4}
                                            maxLength={10000}
                                            value={tile.text}
                                            onChange={(event) => set(tileKey, { text: event.target.value })}
                                        />
                                    )}
                                    {tile.chart && tile.type !== 'text' && tile.type !== 'map' && (
                                        <>
                                            {source && <Text className="wrap-anywhere">{source.title}</Text>}
                                            {tables[tile.chart.version_id] ? (
                                                <ChartEditor
                                                    // The id of the server comes with the first save, and the editor stays.
                                                    chart={{ ...tile.chart, id: key(tile.chart.id) }}
                                                    kind={tile.type}
                                                    layers={tables[tile.chart.version_id]!}
                                                    hasOrderedBars
                                                    onChange={(question, type) =>
                                                        set(tileKey, {
                                                            type,
                                                            chart: { ...tile.chart!, question },
                                                        })
                                                    }
                                                />
                                            ) : (
                                                <Text>
                                                    {source
                                                        ? t('Loading…')
                                                        : t(
                                                              whyMissing({
                                                                  titles: [],
                                                                  dataset: null,
                                                                  is_held_back: false,
                                                              }),
                                                          )}
                                                </Text>
                                            )}
                                        </>
                                    )}
                                    {tile.type === 'map' && (
                                        <DraftMap
                                            content={content}
                                            state={state}
                                            change={change}
                                            keyOf={key}
                                            sources={sources}
                                            maps={maps}
                                            choices={choices}
                                        />
                                    )}
                                </Card>
                            </li>
                        );
                    })}
                </ul>
            </section>

            {full ? (
                <Text>{t('A dashboard has at most :most tiles.', { most: MOST_TILES })}</Text>
            ) : (
                <div className="flex flex-col items-start gap-3">
                    <AddDataset
                        prop="table_choices"
                        label={t('Add a number or chart')}
                        choices={tableChoices}
                        onAdd={(source) => {
                            setAdded((all) => [...all, source]);
                            const chart = { id: newId(), version_id: source.version_id, question: freshQuestion(1) };
                            setTiles((all) => [...all, { ...newTile('number'), chart }]);
                        }}
                    />
                    <div className="flex flex-wrap gap-3">
                        <Button onClick={() => setTiles((all) => [...all, newTile('text')])}>{t('Add a text')}</Button>
                        {!tiles.some((tile) => tile.type === 'map') && (
                            <Button onClick={() => setTiles((all) => [...all, newTile('map')])}>
                                {t('Add a map')}
                            </Button>
                        )}
                    </div>
                </div>
            )}

            <DraftStatus state={state} errors={errors} />
            {actions(state === 'saved')}
        </>
    );
}
