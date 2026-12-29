import { Button, Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import { useState } from 'react';

import MapKeys from '@/components/MapKeys';
import Markdown from '@/components/Markdown';
import PresentationCharts, { type Parts } from '@/components/PresentationCharts';
import PresentationMap from '@/components/PresentationMap';

import Status from '@/components/Status';
import Story from '@/components/Story';
import TakeDown from '@/components/TakeDown';
import AppLayout from '@/layouts/AppLayout';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { day } from '@/lib/day';
import { t } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';
import { mapLayers, type ContentLayer, type PresentationKind, type Source, type PhotoAbout } from '@/lib/presentation';
import type { ReadSection } from '@/lib/story';

interface Props {
    presentation: {
        id: string;
        kind: PresentationKind;
        author: string;
        published_at: string;
        project: { id: string; name: string } | null;
    };
    /** Only what this reader may see. Nothing says that more was there. */
    content: {
        title: string;
        summary: string;
        layers?: ContentLayer[];
        view?: MapVersion['bounds'] | null;
        sections: ReadSection[];
    } & Pick<Parts, 'tiles'>;
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** What is said under each photo, by its id. */
    photos: Record<string, PhotoAbout>;
    is_author: boolean;
    can_take_down: boolean;
}

/** What is published, for its readers. */
export default function Show({ presentation, content, sources, maps, photos, is_author, can_take_down }: Props) {
    const { status } = usePage().props;
    const { project } = presentation;

    return (
        <AppLayout>
            <Head title={content.title} />

            <div className={`flex flex-col gap-6 ${presentation.kind === 'story' ? 'max-w-6xl' : 'max-w-3xl'}`}>
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {content.title}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {t('By :author, :date', { author: presentation.author, date: day(presentation.published_at) })}
                        {project && (
                            <>
                                {' · '}
                                <Link href={`/projects/${project.id}`}>{project.name}</Link>
                            </>
                        )}
                    </Text>
                </div>
                {content.summary && <Markdown text={content.summary} />}
                {presentation.kind === 'story' ? (
                    // Published again, the story starts afresh.
                    <Story
                        key={presentation.published_at}
                        id={presentation.id}
                        content={content}
                        maps={maps}
                        sources={sources}
                        photos={photos}
                    />
                ) : (
                    <PresentationCharts id={presentation.id} content={content} />
                )}

                {presentation.kind === 'map' && (
                    // Published again, the map starts afresh.
                    <ReadersMap
                        key={presentation.published_at}
                        layers={mapLayers(content.layers ?? [], maps, sources)}
                        view={content.view ?? null}
                    />
                )}

                {sources.length > 0 && (
                    <section className="flex flex-col gap-3">
                        <Heading size="lg" level={2}>
                            {t('Datasets')}
                        </Heading>
                        <ul className="flex flex-col gap-2">
                            {sources.map((source) => (
                                <li key={source.version_id}>
                                    <Text className="wrap-anywhere">
                                        <Link href={`/datasets/${source.dataset_id}`}>{source.title}</Link>
                                        {' · '}
                                        {t('Version :number', { number: source.number })}
                                        {' · '}
                                        {licenceName(source.licence)}
                                    </Text>
                                </li>
                            ))}
                        </ul>
                    </section>
                )}

                {(is_author || can_take_down) && (
                    <div className="flex flex-wrap gap-3">
                        {is_author && (
                            <Button href={`/presentations/${presentation.id}/edit`}>{t('Your draft')}</Button>
                        )}
                        {can_take_down && <TakeDown id={presentation.id} isAuthor={is_author} />}
                    </div>
                )}
            </div>
        </AppLayout>
    );
}

/** The map and its legend, where the reader switches layers for themselves. */
function ReadersMap({ layers, view }: { layers: MapLayer[]; view: MapVersion['bounds'] | null }) {
    const [changes, setChanges] = useState<Record<string, Partial<MapLayer>>>({});
    // A layer that the reader may not see any more is off the map and out of the list, without a word.
    const [ended, setEnded] = useState<string[]>([]);
    const [zoom, setZoom] = useState<number>();
    const shown = layers
        .filter((layer) => !ended.includes(layer.id))
        .map((layer) => ({ ...layer, ...changes[layer.id] }));

    return (
        <>
            <PresentationMap
                layers={shown}
                view={view}
                onZoom={setZoom}
                onLayerEnded={(id) => setEnded((all) => [...all, id])}
            />
            <MapKeys
                layers={shown}
                zoom={zoom}
                onChange={(id, change) => setChanges((all) => ({ ...all, [id]: { ...all[id], ...change } }))}
            />
        </>
    );
}
