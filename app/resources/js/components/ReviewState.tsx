import { Callout, Text } from '@fluxui-dev/react';

import TakeBack from '@/components/TakeBack';
import { day } from '@/lib/day';
import { asked, decided, type Review } from '@/lib/reviews';
import { t } from '@/lib/i18n';

interface Props {
    review: Review;
    /** Only the owner can take it back. */
    isOwner: boolean;
}

/** What the owner has sent for a review, and what became of it. */
export default function ReviewState({ review, isOwner }: Props) {
    if (review.approved !== null) {
        return (
            <Callout
                variant={review.approved ? 'success' : 'warning'}
                heading={review.approved ? t('Approved after a review') : t('Refused after a review')}
            >
                <Asked review={review} />
                <Text>{decided(review)}</Text>
                {review.answer && (
                    <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                        {t('“:text”', { text: review.answer })}
                    </Text>
                )}
            </Callout>
        );
    }

    return (
        <Callout
            heading={
                review.group
                    ? t('Waits for a review by “:group”', { group: review.group })
                    : t('Nobody can review this any more')
            }
        >
            <Asked review={review} />
            <Text>
                {review.group
                    ? review.asks.kind === 'publish'
                        ? t('Sent on :date. They can read the draft until one of them decides.', {
                              date: day(review.created_at),
                          })
                        : t('Sent on :date. They can see the dataset until one of them decides.', {
                              date: day(review.created_at),
                          })
                    : t('The group that you sent it to is deleted. Take it back, then send it again.')}
            </Text>
            {isOwner && (
                <div>
                    <TakeBack path={`/reviews/${review.id}`} label={t('Take it back')} />
                </div>
            )}
        </Callout>
    );
}

function Asked({ review }: { review: Review }) {
    return (
        <>
            {asked(review.asks).map((line) => (
                <Text key={line}>{line}</Text>
            ))}
        </>
    );
}
