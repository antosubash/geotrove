import { Heading, Link, Text } from '@fluxui-dev/react';

import Dashboard from '@/components/Dashboard';
import Markdown from '@/components/Markdown';
import ReadersMap from '@/components/ReadersMap';
import Story from '@/components/Story';
import type { Choice } from '@/lib/choice';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';
import type { ContentTile } from '@/lib/map-draft';
import { mapLayers, type ContentLayer, type PhotoAbout, type PresentationKind, type Source } from '@/lib/presentation';
import { isFramed } from '@/lib/reader-requests';
import type { ReadSection } from '@/lib/story';

export interface BodyProps {
    /** The page where people read it, such as `/presentations/…`. */
    readAt: string;
    kind: PresentationKind;
    /** Only what this reader may see. Nothing says that more was there. */
    content: {
        title: string;
        summary: string;
        layers?: ContentLayer[];
        view?: MapVersion['bounds'] | null;
        sections: ReadSection[];
        tiles: ContentTile[];
        choice?: Choice | null;
    };
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** What is said under each photo, by its id. */
    photos: Record<string, PhotoAbout>;
    /** On a page that the map fills: where the map goes, and `null` until that is there. */
    stage?: HTMLElement | null;
}

/** All of a map, a story or a dashboard below its title, for its readers and for those who review it. */
export default function PresentationBody({ readAt, kind, content, sources, maps, photos, stage }: BodyProps) {
    const layers = mapLayers(content.layers ?? [], maps, sources);

    return (
        <>
            {content.summary && <Markdown text={content.summary} />}
            {kind === 'story' && (
                <Story readAt={readAt} content={content} maps={maps} sources={sources} photos={photos} stage={stage} />
            )}
            {kind === 'dashboard' && (
                <Dashboard
                    readAt={readAt}
                    tiles={content.tiles}
                    layers={layers}
                    view={content.view ?? null}
                    choice={content.choice}
                />
            )}
            {kind === 'map' && <ReadersMap layers={layers} view={content.view ?? null} stage={stage} />}

            {sources.length > 0 && (
                <section className="flex flex-col gap-3">
                    <Heading size="lg" level={2}>
                        {t('Datasets')}
                    </Heading>
                    <ul className="flex flex-col gap-2">
                        {sources.map((source) => (
                            <li key={source.version_id}>
                                <Text className="wrap-anywhere">
                                    <Link
                                        href={`/datasets/${source.dataset_id}`}
                                        // The page of a dataset cannot be framed.
                                        {...(isFramed() && { target: '_blank', rel: 'noopener' })}
                                    >
                                        {source.title}
                                    </Link>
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
        </>
    );
}
