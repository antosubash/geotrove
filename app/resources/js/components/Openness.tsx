import { Button, Text } from '@fluxui-dev/react';

import { FoldHeading } from '@/components/Fold';
import { day } from '@/lib/day';
import type { AgreedAccess, Offered } from '@/lib/project';
import type { Review } from '@/lib/reviews';
import ReviewState from '@/components/ReviewState';
import { msg, t } from '@/lib/i18n';

export type SeenBy = 'nobody' | 'members' | 'staff' | 'staff_and_members' | 'everyone';

interface Props {
    datasetId: string;
    seenBy: SeenBy;
    agreed: AgreedAccess | null;
    /** When it becomes public by itself, if that lies ahead. */
    publicFrom: string | null;
    /** Whether everyone finds it who may not open it. */
    onRequest: Offered | null;
    /** What the owner has last sent for a review. */
    review: Review | null;
    isCollection?: boolean;
}

const texts: Record<SeenBy, string> = {
    nobody: msg('Only you and the people you share it with can see it.'),
    members: msg('The members of its project can see this dataset.'),
    staff: msg('All staff can see and download this dataset.'),
    staff_and_members: msg('All staff and the members of its project can see and download this dataset.'),
    everyone: msg('This dataset is public. Everyone can see and download it, also without an account.'),
};

/** Of a collection, which opens photo by photo. */
const ofPhotos: Record<SeenBy, string> = {
    nobody: msg('Only you and the people you share it with can see it. They see the photos that are checked.'),
    members: msg('The members of its project can see the photos that are checked.'),
    staff: msg('All staff can see the photos that are checked.'),
    staff_and_members: msg('All staff and the members of its project can see the photos that are checked.'),
    everyone: msg(
        'This collection is public. Everyone can see the photos that are checked and have an open licence, also without an account.',
    ),
};

/** Who sees the dataset now and later, apart from the people that the owner shares it with. */
export function whoSees(
    seenBy: SeenBy,
    agreed: AgreedAccess | null,
    publicFrom: string | null,
    onRequest: Offered | null,
    isCollection = false,
): string[] {
    const said = [t((isCollection ? ofPhotos : texts)[seenBy])];
    if (agreed === 'public' && seenBy !== 'everyone') {
        said.push(t('You agreed to make it public. That happens as soon as its project is public.'));
    }
    if (agreed === 'internal' && (seenBy === 'nobody' || seenBy === 'members')) {
        said.push(t('You agreed to open it to all staff. They see it as soon as its project is open to them.'));
    }
    if (agreed === 'shared' && seenBy === 'nobody') {
        said.push(t('You agreed to show it to the members of its project. They see it once the project is open.'));
    }
    if (onRequest === 'now') {
        said.push(t('Everyone finds it in the catalog, but has to ask for access.'));
    }
    if (onRequest === 'once_project_is_public') {
        said.push(
            t('You agreed to let everyone find it and ask for access. They find it as soon as its project is public.'),
        );
    }
    if (publicFrom) {
        said.push(
            t('It becomes public by itself on :date, unless its project keeps it closed. Only you see this date.', {
                date: day(publicFrom),
            }),
        );
    }

    return said;
}

/** Who sees the dataset without the owner naming them. Only its owner is given this. */
export default function Openness({ datasetId, seenBy, agreed, publicFrom, onRequest, review, isCollection }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <FoldHeading size="lg">{t('Project and access')}</FoldHeading>
            {whoSees(seenBy, agreed, publicFrom, onRequest, isCollection).map((text) => (
                <Text key={text}>{text}</Text>
            ))}
            {/* Without an answer, one that was approved says nothing that is not above. */}
            {review && (!review.approved || review.answer) && <ReviewState review={review} isOwner />}
            <Button href={`/datasets/${datasetId}/project`} className="self-start">
                {t('Change')}
            </Button>
        </section>
    );
}
