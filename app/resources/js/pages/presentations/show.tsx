import { Button, Callout, Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import { useState } from 'react';

import PresentationBody, { type BodyProps } from '@/components/PresentationBody';
import OtherWebsites from '@/components/dataset-page/OtherWebsites';
import ReviewState from '@/components/ReviewState';
import Status from '@/components/Status';
import TakeDown from '@/components/TakeDown';
import AppLayout, { MenuButton } from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { t } from '@/lib/i18n';
import type { PresentationKind } from '@/lib/presentation';
import type { Review } from '@/lib/reviews';

interface Props extends Pick<BodyProps, 'content' | 'sources' | 'maps' | 'photos'> {
    presentation: {
        id: string;
        kind: PresentationKind;
        author: string;
        published_at: string;
        project: { id: string; name: string } | null;
    };
    is_author: boolean;
    can_take_down: boolean;
    /** The address of its frame for other websites, only for one that is for everyone. */
    embed: string | null;
    /** Everyone sees the project, but not this. Only its author is told. */
    waits_for_everyone: boolean;
    /** What the author has sent for a review, and what became of it. */
    review: Review | null;
}

/** What is published, for its readers. */
export default function Show({
    presentation,
    content,
    sources,
    maps,
    photos,
    is_author,
    can_take_down,
    embed,
    waits_for_everyone,
    review,
}: Props) {
    const { status } = usePage().props;
    const { project } = presentation;

    const [stage, setStage] = useState<HTMLElement | null>(null);
    // A dashboard has more than its map, and a story may have none.
    const hasStage = presentation.kind !== 'dashboard' && !!content.layers?.length;

    return (
        <AppLayout
            top={hasStage && <MenuButton />}
            map={hasStage && <div ref={setStage} className="relative h-full" />}
            pinned={presentation.kind === 'story'}
            quiet={presentation.kind === 'dashboard'}
        >
            <Head title={content.title} />

            <div className={`flex flex-col gap-6 ${presentation.kind === 'map' ? 'max-w-3xl' : 'max-w-6xl'}`}>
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
                {review && review.approved !== true && <ReviewState review={review} isOwner />}
                {waits_for_everyone && review?.approved !== null && (
                    <Callout variant="warning" heading={t('Not everyone sees this yet')}>
                        <Text>
                            {t(
                                'The project is open to everyone, but only its members and staff see this. Publish it again so that everyone gets it.',
                            )}{' '}
                            <Link href={`/presentations/${presentation.id}/publish`}>{t('Publish')}</Link>
                        </Text>
                    </Callout>
                )}
                <PresentationBody
                    // Published again, it starts afresh.
                    key={presentation.published_at}
                    readAt={`/presentations/${presentation.id}`}
                    kind={presentation.kind}
                    content={content}
                    sources={sources}
                    maps={maps}
                    photos={photos}
                    stage={hasStage ? stage : undefined}
                />

                <OtherWebsites
                    address={embed}
                    title={content.title}
                    text={t('Copy these lines into the page. Everyone who visits it sees what a guest sees here.')}
                    // Lower than 600 pixels, the map of a story scrolls away with its text.
                    heights={presentation.kind === 'story' ? ['600', '800'] : ['450', '600', '800']}
                    initial="600"
                />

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
