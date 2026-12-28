import { Button, Callout, Text } from '@fluxui-dev/react';
import { usePoll } from '@inertiajs/react';

import { type Photos, photos as countOf } from '@/lib/photos';

interface Props {
    datasetId: string;
    photos: Photos;
    isOwner: boolean;
}

/** How far covering faces and number plates has come, and what nobody can rely on. Only for those who check photos. */
export default function CoveringProgress({ datasetId, photos, isOwner }: Props) {
    const { waiting, covered, to_check: toCheck, unsure } = photos;
    if (waiting + covered === 0) {
        return null;
    }

    return (
        <Callout heading={waiting > 0 ? 'Faces and number plates are being covered' : 'Faces and number plates'}>
            {waiting > 0 && <Waiting key={intervalOf(waiting)} waiting={waiting} total={waiting + covered} />}
            {covered > 0 && (
                <>
                    <Text>
                        A program has looked for faces and number plates in {countOf(covered)}, to cover them. It can
                        miss some, so look at every photo yourself. Others see a photo only once it is checked.
                        {isOwner && ' Only you can download the originals.'}
                    </Text>
                    <Text variant="strong">
                        {toCheck > 0
                            ? `${countOf(toCheck)} still ${toCheck === 1 ? 'has' : 'have'} to be checked.`
                            : 'No photo is left to check.'}
                        {unsure > 0 && ` The program was unsure about ${unsure.toLocaleString()} of them.`}
                    </Text>
                    <Button
                        href={`/datasets/${datasetId}/check`}
                        variant={toCheck > 0 ? 'primary' : undefined}
                        className="self-start"
                    >
                        {toCheck > 0 ? 'Check the photos' : 'Look at the checked photos'}
                    </Button>
                </>
            )}
        </Callout>
    );
}

/** A photo takes seconds and a large collection hours, and each time the map loads all photos again. */
function intervalOf(waiting: number): number {
    return waiting > 100 ? 120_000 : 15_000;
}

function Waiting({ waiting, total }: { waiting: number; total: number }) {
    usePoll(intervalOf(waiting), { only: ['photos'] });

    return (
        <Text>
            {waiting.toLocaleString()} of {countOf(total)} still {waiting === 1 ? 'waits' : 'wait'}. This page updates
            by itself, and you can close it.
        </Text>
    );
}
