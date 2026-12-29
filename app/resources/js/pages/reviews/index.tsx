import { Callout, Card, Heading, Link, Pagination, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Head, router, usePage } from '@inertiajs/react';
import { useRef } from 'react';

import DecideReview from '@/components/DecideReview';
import Plain from '@/components/Plain';
import Status from '@/components/Status';
import { Contents, type OpenPhotos, type OpenVersion } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { rich, t, tc } from '@/lib/i18n';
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

type List = PaginationProps['paginator'] & { data: Waiting[]; last_page: number };

/** What this person looks at before everyone gets it. */
export default function Reviews({ reviews }: { reviews: List }) {
    const { status } = usePage().props;
    const heading = useRef<HTMLHeadingElement>(null);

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
                            'Someone has to look at a dataset before everyone gets it. Open each one, look at all that is listed, and decide. Until then you can see it, and its owner sees that you opened it.',
                        )}
                    </Text>
                </div>
                <Status message={status} />

                {reviews.data.length === 0 ? (
                    <Text>{t('Nothing waits for your review.')}</Text>
                ) : (
                    <ul className="flex flex-col gap-4">
                        {reviews.data.map((review) => (
                            <li key={review.id}>
                                <Item review={review} onDecided={() => heading.current?.focus()} />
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

function Item({ review, onDecided }: { review: Waiting; onDecided: () => void }) {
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
            <DecideReview id={review.id} seen={review.seen} onDecided={onDecided} />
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
            {!opensFiles(asks) ? (
                <Text>{t('Check that none of these gives away what has to stay secret, such as a place.')}</Text>
            ) : photos ? (
                <Photos photos={photos} />
            ) : (
                <>
                    <Text>{t('The map, and these files as they were uploaded, with everything that is in them:')}</Text>
                    {versions.map((version) => (
                        <div key={version.id} className="flex flex-col gap-2">
                            <Text variant="strong" className="wrap-anywhere">
                                {rich('Version :number: :name (:size)', {
                                    number: version.number,
                                    name: <Plain>{version.name}</Plain>,
                                    size: version.size,
                                })}
                            </Text>
                            {version.withdrawn && (
                                <Text>{t('Withdrawn. It opens if the owner makes it available again.')}</Text>
                            )}
                            {version.unread && <Text>{t('It is not known which columns the file has.')}</Text>}
                            {version.change_note && (
                                <Text className="wrap-anywhere">
                                    {rich('What has changed: :note', { note: <Plain>{version.change_note}</Plain> })}
                                </Text>
                            )}
                            <Contents version={version} />
                        </div>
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
