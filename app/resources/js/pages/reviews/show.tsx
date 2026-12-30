import { Badge, Callout, Card, Heading, Link, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';
import { useRef, useState } from 'react';

import DecideReview from '@/components/DecideReview';
import PresentationBody, { type BodyProps } from '@/components/PresentationBody';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { t } from '@/lib/i18n';
import { kindNames, type PresentationKind } from '@/lib/presentation';
import { asked, type Asks } from '@/lib/reviews';

interface Props extends Pick<BodyProps, 'content' | 'sources' | 'maps' | 'photos'> {
    review: {
        id: string;
        owner: string;
        asks: Asks;
        note: string | null;
        created_at: string;
        has_changed: boolean;
        seen: string;
    };
    presentation: { kind: PresentationKind };
}

/** The draft of a map, a story or a dashboard, for someone who decides whether everyone gets it. */
export default function ShowReview({ review, presentation, content, sources, maps, photos }: Props) {
    const decision = useRef<HTMLHeadingElement>(null);
    const [gone, setGone] = useState(false);

    function onGone() {
        setGone(true);
        // The button that was pressed is gone too.
        decision.current?.focus();
    }

    return (
        <AppLayout quiet={presentation.kind === 'dashboard'}>
            <Head title={t('Review of :title', { title: content.title })} />

            <div className={`flex flex-col gap-6 ${presentation.kind === 'map' ? 'max-w-3xl' : 'max-w-6xl'}`}>
                <div>
                    <Link href="/reviews">{t('Reviews')}</Link>
                    <Heading size="xl" level={1} className="mt-2 wrap-anywhere">
                        {content.title}
                    </Heading>
                </div>
                {!gone && (
                    <Callout heading={t('This waits for your review')}>
                        <div>
                            <Badge size="sm">{t(kindNames[presentation.kind])}</Badge>
                        </div>
                        <Text className="wrap-anywhere">
                            {t('Sent by :name on :date', { name: review.owner, date: day(review.created_at) })}
                        </Text>
                        {asked(review.asks).map((line) => (
                            <Text key={line} variant="strong" className="wrap-anywhere">
                                {line}
                            </Text>
                        ))}
                        {review.note && (
                            <Text className="whitespace-pre-line wrap-anywhere">
                                {t('“:text”', { text: review.note })}
                            </Text>
                        )}
                        <Text>
                            {t('You see what everyone would get. Read all of it, then decide at the end of the page.')}
                        </Text>
                    </Callout>
                )}
                {review.has_changed && !gone && (
                    <Callout
                        variant="warning"
                        heading={t('What everyone would get has changed since it was sent')}
                        text={t('What you see is how it is now, and your decision counts for that.')}
                    />
                )}

                <PresentationBody
                    // Changed in the meantime, it starts afresh.
                    key={review.seen}
                    readAt={`/reviews/${review.id}`}
                    kind={presentation.kind}
                    content={content}
                    sources={sources}
                    maps={maps}
                    photos={photos}
                />

                <Card size="sm" className="flex max-w-3xl flex-col gap-4">
                    <Heading level={2} ref={decision} tabIndex={-1} className="outline-none">
                        {t('Your decision')}
                    </Heading>
                    {gone ? (
                        <>
                            <div role="alert">
                                <Callout
                                    variant="danger"
                                    heading={t('This did not wait for a review any more. Nothing has changed.')}
                                />
                            </div>
                            <Link href="/reviews">{t('Reviews')}</Link>
                        </>
                    ) : (
                        <DecideReview id={review.id} seen={review.seen} onGone={onGone} />
                    )}
                </Card>
            </div>
        </AppLayout>
    );
}
