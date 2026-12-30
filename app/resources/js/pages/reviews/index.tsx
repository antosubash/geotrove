import type { Paginator } from '@/components/PagesOfList';
import { Badge, Button, Callout, Card, Heading, Link, Pagination, Text } from '@fluxui-dev/react';
import { Head, router, usePage } from '@inertiajs/react';
import { useRef, useState } from 'react';

import DecideReview from '@/components/DecideReview';
import Status from '@/components/Status';
import { type OpenPhotos, type OpenVersion, VersionThatOpens } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { t, tc } from '@/lib/i18n';
import { kindNames, type PresentationKind } from '@/lib/presentation';
import { asked, type Asks, opensFiles } from '@/lib/reviews';

/** Something that waits for this person. */
interface Waiting {
    id: string;
    dataset: { id: string; title: string };
    owner: string;
    asks: Asks;
    note: string | null;
    created_at: string;
    versions: OpenVersion[];
    /** Only of a collection. */
    photos: OpenPhotos | null;
    has_changed: boolean;
    seen: string;
}

/** A map, a story or a dashboard that waits for this person. */
interface WaitingDraft {
    id: string;
    presentation: { kind: PresentationKind; title: string };
    owner: string;
    asks: Asks;
    note: string | null;
    created_at: string;
}

type List = Paginator & { data: (Waiting | WaitingDraft)[]; last_page: number };

/** What this person looks at before everyone gets it. */
export default function Reviews({ reviews }: { reviews: List }) {
    const { status } = usePage().props;
    const heading = useRef<HTMLHeadingElement>(null);
    const [gone, setGone] = useState(false);

    function onDecided() {
        setGone(false);
        heading.current?.focus();
    }

    function onGone() {
        setGone(true);
        heading.current?.focus();
        router.reload();
    }

    return (
        <AppLayout>
            <Head title={t('Reviews')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1} ref={heading} tabIndex={-1} className="outline-none">
                        {t('Reviews')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'Someone has to look at what goes to everyone. Open each one, look at everything in it, and decide. Until then you can see it. The owner of a dataset sees that you opened it.',
                        )}
                    </Text>
                </div>
                {gone ? (
                    <div role="alert">
                        <Callout
                            variant="danger"
                            heading={t('This did not wait for a review any more. Nothing has changed.')}
                        />
                    </div>
                ) : (
                    <Status message={status} />
                )}

                {reviews.data.length === 0 ? (
                    <Text>{t('Nothing waits for your review.')}</Text>
                ) : (
                    <ul className="flex flex-col gap-4">
                        {reviews.data.map((review) => (
                            <li key={review.id}>
                                {'presentation' in review ? (
                                    <Draft review={review} />
                                ) : (
                                    <Item review={review} onDecided={onDecided} onGone={onGone} />
                                )}
                            </li>
                        ))}
                    </ul>
                )}
                {reviews.last_page > 1 && (
                    <Pagination
                        paginator={reviews}
                        onPageChange={(page) => router.get('/reviews', { page }, { preserveScroll: false })}
                    />
                )}
            </div>
        </AppLayout>
    );
}

function Draft({ review: { id, presentation, asks, owner, note, created_at } }: { review: WaitingDraft }) {
    return (
        <Card size="sm" className="flex flex-col gap-2">
            <div className="flex">
                <Badge size="sm">{t(kindNames[presentation.kind])}</Badge>
            </div>
            <Heading level={2} className="wrap-anywhere">
                <Link href={`/reviews/${id}`}>{presentation.title}</Link>
            </Heading>
            <Text size="sm" className="wrap-anywhere">
                {t('Sent by :name on :date', { name: owner, date: day(created_at) })}
            </Text>
            {asked(asks).map((line) => (
                <Text key={line} variant="strong" className="wrap-anywhere">
                    {line}
                </Text>
            ))}
            {note && <Text className="whitespace-pre-line wrap-anywhere">{t('“:text”', { text: note })}</Text>}
            <Button href={`/reviews/${id}`} className="self-start">
                {t('Read and decide')}
            </Button>
        </Card>
    );
}

interface ItemProps {
    review: Waiting;
    onDecided: () => void;
    onGone: () => void;
}

function Item({ review, onDecided, onGone }: ItemProps) {
    const { dataset, asks } = review;
    const path =
        asks.kind === 'release' ? `/datasets/${dataset.id}/versions/${asks.number}` : `/datasets/${dataset.id}`;

    return (
        <Card size="sm" className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
                <Heading level={2} className="wrap-anywhere">
                    <Link href={path}>{dataset.title}</Link>
                </Heading>
                <Text size="sm" className="wrap-anywhere">
                    {t('Sent by :name on :date', { name: review.owner, date: day(review.created_at) })}
                </Text>
                {asked(asks).map((line) => (
                    <Text key={line} variant="strong">
                        {line}
                    </Text>
                ))}
                {review.note && (
                    <Text className="whitespace-pre-line wrap-anywhere">{t('“:text”', { text: review.note })}</Text>
                )}
            </div>
            {review.has_changed && (
                <Callout
                    variant="warning"
                    heading={t('The dataset has changed since it was sent')}
                    text={t('What you see is how it is now, and your decision counts for that.')}
                />
            )}
            <WhatEveryoneGets review={review} />
            <DecideReview id={review.id} seen={review.seen} onDecided={onDecided} onGone={onGone} />
        </Card>
    );
}

function WhatEveryoneGets({ review: { asks, versions, photos } }: { review: Waiting }) {
    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={3}>{t('What everyone would get')}</Heading>
            {asks.kind === 'open' && (
                <Text>{t('The title, the description and all other details, and the name of the owner.')}</Text>
            )}
            {asks.kind === 'open' && asks.terms && (
                <div>
                    <Text>{t('Terms for those who ask')}</Text>
                    <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                        {t('“:text”', { text: asks.terms })}
                    </Text>
                </div>
            )}
            {!opensFiles(asks) ? (
                <Text>{t('Check that none of these gives away what has to stay secret, such as a place.')}</Text>
            ) : photos ? (
                <Photos photos={photos} />
            ) : (
                <>
                    <Text>
                        {versions.some((version) => version.has_map)
                            ? t('The map, and these files as they were uploaded, with everything that is in them:')
                            : t('These files as they were uploaded, with everything that is in them:')}
                    </Text>
                    {versions.map((version) => (
                        <VersionThatOpens
                            key={version.id}
                            version={version}
                            withdrawn={t('Withdrawn. It opens if the owner makes it available again.')}
                        />
                    ))}
                </>
            )}
        </div>
    );
}

function Photos({ photos }: { photos: OpenPhotos }) {
    return (
        <>
            <Text>
                {tc(photos.everyone, 'Everyone will see :count photo', 'Everyone will see :count photos')}
                {'. '}
                {t('Also where the photos were taken, but no original and no name of a file.')}
            </Text>
            <Text>
                {t(
                    'Photos that are checked later open to everyone without another review. The owner or an editor checks each one.',
                )}
            </Text>
        </>
    );
}
