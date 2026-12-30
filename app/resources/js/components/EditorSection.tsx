/** One section of a story in the draft of its author. */

import { ChevronDownIcon, ChevronUpIcon, TrashIcon } from '@heroicons/react/16/solid';
import { Button, Card, Checkbox, Heading, Input, Select, Text, Textarea } from '@fluxui-dev/react';
import { useRef, useState } from 'react';

import AddDataset from '@/components/AddDataset';
import ChartEditor from '@/components/ChartEditor';
import PhotoChooser, { type Collection, type PhotoChoices } from '@/components/PhotoChooser';
import StoryPhoto from '@/components/StoryPhoto';
import PresentationMap, { type DrawnMap } from '@/components/PresentationMap';
import { kindOf } from '@/lib/chart';
import { freshQuestion, type TableLayer } from '@/lib/chart-editor';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { newId, viewOf, type ContentSection, type Draft } from '@/lib/map-draft';
import { mapLayers, type ContentLayer, type PhotoAbout, type Source } from '@/lib/presentation';
import { cameraOf, layersAt } from '@/lib/story';
import { firstWords } from '@/lib/story-draft';

type EditorSectionProps = {
    section: ContentSection;
    number: number;
    total: number;
    content: Draft;
    keyOf: (id: string) => string;
    sources: Source[];
    maps: Record<string, MapVersion>;
    tables: Record<string, TableLayer[]>;
    /** Only after the page asked for them. */
    tableChoices?: Source[];
    /** A dataset was chosen for a new chart. */
    onPick: (source: Source) => void;
    photos: Record<string, PhotoAbout>;
    collections?: Collection[];
    photoChoices?: PhotoChoices | null;
    isOpen: boolean;
    onOpen: (isOpen: boolean) => void;
    /** To this place in the list, from 0. */
    onMove: (to: number) => void;
    onRemove: () => void;
    onChange: (next: (section: ContentSection) => ContentSection) => void;
};

export default function EditorSection(props: EditorSectionProps) {
    const { section, number, total, isOpen, onOpen, onMove, onRemove, onChange } = props;
    const name = t('Section :number', { number });

    return (
        <Card size="sm" className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center gap-2">
                <div className="min-w-24 flex-1">
                    <Heading level={3}>{name}</Heading>
                    <Text size="sm" className="truncate">
                        {firstWords(section.text) ||
                            (section.chart ? t('A chart') : section.photo ? t('A photo') : t('Still empty'))}
                    </Text>
                </div>
                <div className="flex items-center gap-2">
                    <Button size="sm" aria-expanded={isOpen} onClick={() => onOpen(!isOpen)}>
                        {isOpen ? t('Close') : t('Edit')}
                    </Button>
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={ChevronUpIcon}
                        aria-label={t('Move section :number up', { number })}
                        disabled={number === 1}
                        onClick={() => onMove(number - 2)}
                    />
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={ChevronDownIcon}
                        aria-label={t('Move section :number down', { number })}
                        disabled={number === total}
                        onClick={() => onMove(number)}
                    />
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={TrashIcon}
                        aria-label={t('Remove section :number', { number })}
                        onClick={() => {
                            const holds = section.text.trim() !== '' || section.chart || section.photo || section.view;
                            if (
                                !holds ||
                                window.confirm(t('Remove section :number with all that it holds?', { number }))
                            ) {
                                onRemove();
                            }
                        }}
                    />
                </div>
            </div>
            {isOpen && (
                <>
                    <Textarea
                        label={t('Text of the section')}
                        description={t('It may have headings, bold, italics, lists and links.')}
                        rows={6}
                        maxLength={10000}
                        value={section.text}
                        onChange={(event) => onChange((one) => ({ ...one, text: event.target.value }))}
                    />
                    {props.content.layers.length > 0 && <SectionMap {...props} />}
                    <SectionPhoto {...props} />
                    <SectionChart {...props} />
                </>
            )}
        </Card>
    );
}

/** Where the map is at this section, and what it shows there. */
function SectionMap({ section, content, keyOf, sources, maps, onChange }: EditorSectionProps) {
    const map = useRef<DrawnMap>(undefined);
    const [ready, setReady] = useState(false);
    const [ended, setEnded] = useState<string[]>([]);
    const layers = layersAt(content.layers, section).map((layer) => ({ ...layer, id: keyOf(layer.id) }));
    // The map keeps its place on its own, so a view that is forgotten has to be left.
    const forget = () => {
        onChange((one) => ({ ...one, view: null }));
        const camera = cameraOf({ ...section, view: null }, content.view, mapLayers(layers, maps, sources));
        if (!camera) return;
        const [west, south, east, north] = camera.box;
        map.current?.fitBounds(
            [
                [west, south],
                [east, north],
            ],
            { padding: camera.padding, maxZoom: camera.maxZoom },
        );
    };
    const nameOf = (layer: ContentLayer) =>
        layer.title || sources.find((source) => source.version_id === layer.version_id)?.title || t('Dataset');

    return (
        <fieldset className="flex min-w-0 flex-col gap-3">
            <legend className="mb-2 text-sm font-medium text-zinc-800 dark:text-white">{t('The map here')}</legend>
            <PresentationMap
                layers={mapLayers(layers, maps, sources).filter((layer) => !ended.includes(layer.id))}
                view={section.view ?? content.view}
                height="h-64"
                names={[t('Map of this section'), t('Move the map of this section')]}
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
                        onChange((one) => ({ ...one, view }));
                    }}
                >
                    {t('Use this view')}
                </Button>
                {section.view && (
                    <Button variant="ghost" onClick={forget}>
                        {t('Forget the view')}
                    </Button>
                )}
                <Text>
                    {section.view
                        ? t('The map moves to the view that you chose.')
                        : content.view
                          ? t('The map moves to where the story opens.')
                          : t('The map moves to the datasets that are shown here.')}
                </Text>
            </div>
            {[...content.layers].reverse().map((layer) => {
                const isShown = section.shown.includes(layer.id);
                const series = maps[layer.version_id]?.series;
                const times = series?.[layer.variable]?.times;

                return (
                    <div key={keyOf(layer.id)} className="flex flex-col gap-2">
                        <Checkbox
                            label={<span className="flex min-h-6 items-center wrap-anywhere">{nameOf(layer)}</span>}
                            checked={isShown}
                            onCheckedChange={(checked) =>
                                onChange((one) => ({
                                    ...one,
                                    shown: checked
                                        ? [...one.shown, layer.id]
                                        : one.shown.filter((id) => id !== layer.id),
                                }))
                            }
                        />
                        {isShown && times && times.length > 1 && (
                            <Select
                                label={t('Time of :title here', { title: nameOf(layer) })}
                                value={String(section.steps[layer.id] ?? layer.step)}
                                onValueChange={(value) =>
                                    onChange((one) => ({
                                        ...one,
                                        steps: { ...one.steps, [layer.id]: Number(value) },
                                    }))
                                }
                            >
                                {times.map((time, step) => (
                                    <Select.Option key={step} value={String(step)}>
                                        {time ?? String(step + 1)}
                                    </Select.Option>
                                ))}
                            </Select>
                        )}
                    </div>
                );
            })}
        </fieldset>
    );
}

/** One photo, from a collection that the author may open. */
function SectionPhoto({ section, photos, collections, photoChoices, onChange }: EditorSectionProps) {
    const { photo } = section;

    if (!photo) {
        return (
            <PhotoChooser
                collections={collections}
                choices={photoChoices}
                onChoose={(image) =>
                    onChange((one) => ({ ...one, photo: { id: newId(), image_id: image, description: '' } }))
                }
            />
        );
    }

    return (
        <fieldset className="flex min-w-0 flex-col gap-3">
            <legend className="mb-2 text-sm font-medium text-zinc-800 dark:text-white">{t('Photo')}</legend>
            <StoryPhoto key={photo.image_id} photo={photo} about={photos[photo.image_id]} size="small" />
            {photos[photo.image_id]?.is_hidden && (
                <Text>
                    {t('Readers do not get this photo now, because it is withheld, reported or not checked again.')}
                </Text>
            )}
            <Input
                label={t('What is in the photo')}
                description={t('Read to those who cannot see it.')}
                maxLength={255}
                value={photo.description}
                onChange={(event) =>
                    onChange((one) => ({
                        ...one,
                        photo: one.photo && { ...one.photo, description: event.target.value },
                    }))
                }
            />
            <Button variant="ghost" className="self-start" onClick={() => onChange((one) => ({ ...one, photo: null }))}>
                {t('Remove the photo')}
            </Button>
        </fieldset>
    );
}

/** One chart, from a dataset with rows: one of the map, one that another section charts, or one found by name. */
function SectionChart({ section, content, sources, tables, tableChoices, onPick, onChange }: EditorSectionProps) {
    const { chart } = section;
    const charted = (content.sections ?? []).flatMap(({ chart }) => (chart ? [chart] : []));
    const versions = [...new Set([...content.layers, ...charted].map(({ version_id }) => version_id))].filter(
        (version) => (tables[version]?.length ?? 0) > 0,
    );
    const titleOf = (version: string) => sources.find((one) => one.version_id === version)?.title ?? t('Dataset');
    const chartOf = (version: string) => ({
        id: chart?.id ?? newId(),
        version_id: version,
        // A dataset that was just chosen has no tables here yet. It has at least a first one.
        question: freshQuestion(tables[version]?.[0]?.layer ?? 1),
    });

    if (chart && !sources.some((source) => source.version_id === chart.version_id)) {
        return (
            <div className="flex flex-col items-start gap-3">
                <Text>{t('You cannot open this dataset any more, or it is gone.')}</Text>
                <Button variant="ghost" onClick={() => onChange((one) => ({ ...one, chart: null }))}>
                    {t('Remove the chart')}
                </Button>
            </div>
        );
    }
    if (!chart) {
        return (
            <div className="flex flex-col items-start gap-3">
                {versions.length > 0 && (
                    <Button onClick={() => onChange((one) => ({ ...one, chart: chartOf(versions[0]!) }))}>
                        {t('Add a chart')}
                    </Button>
                )}
                <AddDataset
                    prop="table_choices"
                    label={versions.length > 0 ? t('Add a chart of another dataset') : t('Add a chart')}
                    choices={tableChoices}
                    onAdd={(source) => {
                        onPick(source);
                        onChange((one) => ({ ...one, chart: chartOf(source.version_id) }));
                    }}
                />
            </div>
        );
    }

    return (
        <fieldset className="flex min-w-0 flex-col gap-4">
            <legend className="mb-2 text-sm font-medium text-zinc-800 dark:text-white">{t('Chart')}</legend>
            {versions.length > 1 || (tables[chart.version_id] && !versions.includes(chart.version_id)) ? (
                <Select
                    label={t('Dataset of the chart')}
                    placeholder={t('Choose a dataset')}
                    value={versions.includes(chart.version_id) ? chart.version_id : ''}
                    onValueChange={(version) =>
                        versions.includes(version) && onChange((one) => ({ ...one, chart: chartOf(version) }))
                    }
                >
                    {versions.map((version) => (
                        <Select.Option key={version} value={version}>
                            {titleOf(version)}
                        </Select.Option>
                    ))}
                </Select>
            ) : (
                <Text className="wrap-anywhere">{titleOf(chart.version_id)}</Text>
            )}
            {tables[chart.version_id] ? (
                <ChartEditor
                    chart={chart}
                    kind={kindOf(chart.question)}
                    layers={tables[chart.version_id]!}
                    onChange={(question) =>
                        onChange((one) => ({ ...one, chart: one.chart && { ...one.chart, question } }))
                    }
                />
            ) : (
                <Text role="status">{t('Loading…')}</Text>
            )}
            <Button variant="ghost" className="self-start" onClick={() => onChange((one) => ({ ...one, chart: null }))}>
                {t('Remove the chart')}
            </Button>
        </fieldset>
    );
}
