import { Button, Heading, Text } from '@fluxui-dev/react';

export type SeenBy = 'nobody' | 'members' | 'everyone';

interface Props {
    datasetId: string;
    seenBy: SeenBy;
    agreed: 'shared' | 'public' | null;
}

const texts: Record<SeenBy, string> = {
    nobody: 'Only you and the people you share it with can see it.',
    members: 'The members of its project can see this dataset.',
    everyone: 'This dataset is public. Everyone can see and download it, also without an account.',
};

/** Who sees the dataset without the owner naming them. Only its owner is given this. */
export default function Openness({ datasetId, seenBy, agreed }: Props) {
    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Project and public access
            </Heading>
            <Text>{texts[seenBy]}</Text>
            {agreed === 'public' && seenBy !== 'everyone' && (
                <Text>You agreed to make it public. That happens as soon as its project is public.</Text>
            )}
            {agreed === 'shared' && seenBy === 'nobody' && (
                <Text>You agreed to show it to the members of its project. They see it once the project is open.</Text>
            )}
            <Button href={`/datasets/${datasetId}/project`} className="self-start">
                Change
            </Button>
        </section>
    );
}
