/** Where the author of a story puts its datasets on a map and writes its sections. */

import { Button, Heading, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import DraftMap from '@/components/DraftMap';
import { DraftChanged, DraftStatus, DraftTexts } from '@/components/DraftParts';
import EditorSection from '@/components/EditorSection';
import type { Collection, PhotoChoices } from '@/components/PhotoChooser';
import type { TableLayer } from '@/lib/chart-editor';
import type { MapVersion } from '@/lib/dataset-map';
import { t, tc } from '@/lib/i18n';
import { moved, type Draft } from '@/lib/map-draft';
import type { Source, PhotoAbout } from '@/lib/presentation';
import { chartsOf, MOST_SECTIONS, newSection, withoutGoneLayers } from '@/lib/story-draft';
import { useDraft } from '@/lib/use-draft';
import { useLatestReload } from '@/lib/use-latest-reload';

type StoryEditorProps = {
    id: string;
    revision: number;
    content: Draft;
    /** The datasets of the draft that the author may open. */
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** The tables that a chart can ask about, by version. */
    tables: Record<string, TableLayer[]>;
    /** Only after the page asked for them. */
    choices?: Source[];
    /** Only those with rows, for a new chart. */
    tableChoices?: Source[];
    /** What is said under each photo of the draft. */
    photos: Record<string, PhotoAbout>;
    /** Only after the page asked for them, as the next one. */
    collections?: Collection[];
    photoChoices?: PhotoChoices | null;
    /** What goes below the title, and what the author can do with the whole draft. */
    heading: ReactNode;
    actions: (saved: boolean) => ReactNode;
};

export default function StoryEditor(props: StoryEditorProps) {
    const { id, sources, maps, tables, choices, heading, actions } = props;
    const { content, state, errors, change, key, stopAsking } = useDraft(id, props.revision, props.content);
    const sections = content.sections ?? [];
    const [open, setOpen] = useState<string>();

    // Of a dataset that was added since the page came.
    const reload = useLatestReload();
    const charted = sections.flatMap(({ chart }) => (chart ? [chart] : []));
    const missing = [...content.layers, ...charted].flatMap(({ version_id }) =>
        tables[version_id] ? [] : [version_id],
    );
    // Those of a new chart, whose title the page does not have yet.
    const [picked, setPicked] = useState<Source[]>([]);
    const known = [...sources, ...picked.filter((one) => !sources.some((s) => s.version_id === one.version_id))];
    const unknown = sections.flatMap(({ photo }) => (photo && !props.photos[photo.image_id] ? [photo.image_id] : []));
    useEffect(() => {
        const only = [...(missing.length > 0 ? ['sources', 'tables'] : []), ...(unknown.length > 0 ? ['photos'] : [])];
        if (state === 'saved' && only.length > 0) reload({ only });
    }, [state, missing.join(), unknown.join()]);

    const update = (next: (all: NonNullable<Draft['sections']>) => NonNullable<Draft['sections']>) =>
        change((draft) => ({ ...draft, sections: next(draft.sections ?? []) }));

    // A new section is where the author goes on.
    const added = useRef<HTMLLIElement>(null);
    const [isAdded, setIsAdded] = useState(false);
    useEffect(() => {
        if (isAdded) added.current?.scrollIntoView({ block: 'nearest' });
        setIsAdded(false);
    }, [isAdded]);

    return (
        <>
            <Head title={content.title} />
            {heading}

            <DraftChanged state={state} stopAsking={stopAsking} />
            <DraftTexts
                title={content.title}
                summary={content.summary}
                description={t('Shown above the story. It may have headings, bold, italics, lists and links.')}
                onChange={(text) => change((draft) => ({ ...draft, ...text }))}
            />
            <DraftMap
                content={content}
                state={state}
                change={(next) =>
                    change((draft) => {
                        const tidied = withoutGoneLayers(next(draft), draft);
                        const lost = chartsOf(draft) - chartsOf(tidied);
                        const question = tc(
                            lost,
                            'This also removes :count chart of this dataset from the sections.',
                            'This also removes :count charts of this dataset from the sections.',
                        );

                        return lost > 0 && !window.confirm(question) ? draft : tidied;
                    })
                }
                keyOf={key}
                sources={sources}
                maps={maps}
                choices={choices}
            />

            <section className="flex flex-col gap-3">
                <Heading size="lg" level={2}>
                    {t('Sections')}
                </Heading>
                <Text>
                    {t(
                        'Readers scroll through the sections, and the map follows. A section needs a text, a chart or a photo.',
                    )}
                </Text>
                <ol className="flex flex-col gap-3">
                    {sections.map((section, index) => (
                        <li key={key(section.id)} ref={index === sections.length - 1 ? added : undefined}>
                            <EditorSection
                                section={section}
                                number={index + 1}
                                total={sections.length}
                                content={content}
                                keyOf={key}
                                sources={known}
                                maps={maps}
                                tables={tables}
                                tableChoices={props.tableChoices}
                                onPick={(source) => setPicked((all) => [...all, source])}
                                photos={props.photos}
                                collections={props.collections}
                                photoChoices={props.photoChoices}
                                isOpen={open === key(section.id)}
                                onOpen={(isOpen) => setOpen(isOpen ? key(section.id) : undefined)}
                                onMove={(to) => update((all) => moved(all, index, to))}
                                onRemove={() => update((all) => all.filter((one) => key(one.id) !== key(section.id)))}
                                onChange={(next) =>
                                    update((all) =>
                                        all.map((one) => (key(one.id) === key(section.id) ? next(one) : one)),
                                    )
                                }
                            />
                        </li>
                    ))}
                </ol>
                {sections.length >= MOST_SECTIONS ? (
                    <Text>{t('A story has at most :most sections.', { most: MOST_SECTIONS })}</Text>
                ) : (
                    <Button
                        variant="primary"
                        className="self-start"
                        onClick={() => {
                            const section = newSection(content);
                            update((all) => [...all, section]);
                            setOpen(section.id);
                            setIsAdded(true);
                        }}
                    >
                        {t('Add a section')}
                    </Button>
                )}
            </section>

            <DraftStatus state={state} errors={errors} />
            {actions(state === 'saved')}
        </>
    );
}
