/** Where the author of a dashboard puts its tiles together. It saves what they do as they go. */

import { Button, Heading, Input, Radio, Text, Textarea } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';
import type { ReactNode } from 'react';

import AddDataset from '@/components/AddDataset';
import ChartEditor from '@/components/ChartEditor';
import ChoiceEditor from '@/components/ChoiceEditor';
import DraftMap from '@/components/DraftMap';
import { DraftChanged, DraftStatus, DraftTexts } from '@/components/DraftParts';
import SortableCard, { useDragOrder } from '@/components/SortableCard';
import { freshQuestion, type TableLayer } from '@/lib/chart-editor';
import { pruned } from '@/lib/choice';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { moved, newId, type ContentTile, type Draft } from '@/lib/map-draft';
import { whyMissing, type Source } from '@/lib/presentation';
import { useDraft } from '@/lib/use-draft';
import { useDraftSources } from '@/lib/use-draft-sources';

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
    const { content, state, errors, change: save, key, stopAsking } = useDraft(id, props.revision, props.content);
    // Whatever takes a chart or a layer away takes its column of the choice along.
    const change = (update: (draft: Draft) => Draft) => save((draft) => pruned(update(draft)));
    const tiles = content.tiles ?? [];
    const named = [...tiles.flatMap(({ chart }) => (chart ? [chart] : [])), ...content.layers];
    const missing = named.flatMap(({ version_id }) => (tables[version_id] ? [] : [version_id]));
    const { known, add } = useDraftSources(sources, state, missing, ['sources', 'tables']);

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
    const drag = useDragOrder((from, to) => setTiles((all) => moved(all, from, to)));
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
                            <SortableCard
                                key={tileKey}
                                name={name}
                                drag={drag}
                                index={index}
                                up={index - 1}
                                down={index + 1}
                                count={tiles.length}
                                onRemove={() => remove(tile)}
                            >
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
                                    onValueChange={(width) => set(tileKey, { width: width as ContentTile['width'] })}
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
                            </SortableCard>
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
                            add(source);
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

            <ChoiceEditor
                content={content}
                tables={tables}
                sources={known}
                onChange={(choice) => change((draft) => ({ ...draft, choice }))}
            />

            <DraftStatus state={state} errors={errors} />
            {actions(state === 'saved')}
        </>
    );
}
