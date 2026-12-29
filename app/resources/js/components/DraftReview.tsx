import { Callout, Text } from '@fluxui-dev/react';

import ReviewState from '@/components/ReviewState';
import { t } from '@/lib/i18n';
import type { Review } from '@/lib/reviews';

/** What the author has sent for a review, beside the draft. */
export default function DraftReview({ review }: { review: Review }) {
    return (
        <>
            <div role="status" className="empty:sr-only">
                {review.has_ended && (
                    <Callout
                        variant="warning"
                        heading={t('Your draft does not wait for a review any more')}
                        text={t('You have changed it. Send it again when it is ready.')}
                    />
                )}
            </div>
            {!review.has_ended && (
                <div className="flex flex-col gap-2">
                    <ReviewState review={review} isOwner />
                    {review.approved === null && <Text>{t('If you change the draft, the review ends.')}</Text>}
                </div>
            )}
        </>
    );
}
