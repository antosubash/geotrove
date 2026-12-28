import { Button, Heading, Text } from '@fluxui-dev/react';

import { day } from '@/lib/day';
import type { AgreedAccess } from '@/lib/project';

export type SeenBy = 'nobody' | 'members' | 'staff' | 'staff_and_members' | 'everyone';

interface Props {
    datasetId: string;
    seenBy: SeenBy;
    agreed: AgreedAccess | null;
    /** When it becomes public by itself, if that lies ahead. */
    publicFrom: string | null;
    isCollection?: boolean;
}

const texts: Record<SeenBy, string> = {
    nobody: 'Only you and the people you share it with can see it.',
    members: 'The members of its project can see this dataset.',
    staff: 'All staff can see and download this dataset.',
    staff_and_members: 'All staff and the members of its project can see and download this dataset.',
    everyone: 'This dataset is public. Everyone can see and download it, also without an account.',
};

/** Of a collection, which opens photo by photo. */
const ofPhotos: Record<SeenBy, string> = {
    nobody: 'Only you and the people you share it with can see it. They see the photos that are checked.',
    members: 'The members of its project can see the photos that are checked.',
    staff: 'All staff can see the photos that are checked.',
    staff_and_members: 'All staff and the members of its project can see the photos that are checked.',
    everyone:
        'This collection is public. Everyone can see the photos that are checked and have an open licence, also without an account.',
};

/** Who sees the dataset now and later, apart from the people that the owner shares it with. */
export function whoSees(
    seenBy: SeenBy,
    agreed: AgreedAccess | null,
    publicFrom: string | null,
    isCollection = false,
): string[] {
    const said = [(isCollection ? ofPhotos : texts)[seenBy]];
    if (agreed === 'public' && seenBy !== 'everyone') {
        said.push('You agreed to make it public. That happens as soon as its project is public.');
    }
    if (agreed === 'internal' && (seenBy === 'nobody' || seenBy === 'members')) {
        said.push('You agreed to open it to all staff. They see it as soon as its project is open to them.');
    }
    if (agreed === 'shared' && seenBy === 'nobody') {
        said.push('You agreed to show it to the members of its project. They see it once the project is open.');
    }
    if (publicFrom) {
        said.push(
            `It becomes public by itself on ${day(publicFrom)}, unless its project keeps it closed. Only you see this date.`,
        );
    }

    return said;
}

/** Who sees the dataset without the owner naming them. Only its owner is given this. */
export default function Openness({ datasetId, seenBy, agreed, publicFrom, isCollection }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Project and access
            </Heading>
            {whoSees(seenBy, agreed, publicFrom, isCollection).map((text) => (
                <Text key={text}>{text}</Text>
            ))}
            <Button href={`/datasets/${datasetId}/project`} className="self-start">
                Change
            </Button>
        </section>
    );
}
