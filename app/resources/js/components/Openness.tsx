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
}

/** Apart from the people that the owner shares it with. */
export const seenByTexts: Record<SeenBy, string> = {
    nobody: 'Only you and the people you share it with can see it.',
    members: 'The members of its project can see this dataset.',
    staff: 'All staff can see and download this dataset.',
    staff_and_members: 'All staff and the members of its project can see and download this dataset.',
    everyone: 'This dataset is public. Everyone can see and download it, also without an account.',
};

/** Who sees the dataset without the owner naming them. Only its owner is given this. */
export default function Openness({ datasetId, seenBy, agreed, publicFrom }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Project and access
            </Heading>
            <Text>{seenByTexts[seenBy]}</Text>
            {agreed === 'public' && seenBy !== 'everyone' && (
                <Text>You agreed to make it public. That happens as soon as its project is public.</Text>
            )}
            {agreed === 'internal' && (seenBy === 'nobody' || seenBy === 'members') && (
                <Text>You agreed to open it to all staff. They see it as soon as its project is open to them.</Text>
            )}
            {agreed === 'shared' && seenBy === 'nobody' && (
                <Text>You agreed to show it to the members of its project. They see it once the project is open.</Text>
            )}
            {publicFrom && (
                <Text>
                    It becomes public by itself on {day(publicFrom)}, unless its project keeps it closed. Only you see
                    this date.
                </Text>
            )}
            <Button href={`/datasets/${datasetId}/project`} className="self-start">
                Change
            </Button>
        </section>
    );
}
