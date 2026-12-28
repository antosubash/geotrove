import { Callout, Text } from '@fluxui-dev/react';
import { usePoll } from '@inertiajs/react';

import { type Photos, photos as countOf } from '@/lib/photos';

/** How far covering faces and number plates has come, and what the owner cannot rely on. */
export default function CoveringProgress({ photos }: { photos: Photos }) {
    const { waiting, covered } = photos;
    if (waiting + covered === 0) {
        return null;
    }

    return (
        <Callout heading={waiting > 0 ? 'Faces and number plates are being covered' : 'Faces and number plates'}>
            {waiting > 0 && <Waiting key={intervalOf(waiting)} waiting={waiting} total={waiting + covered} />}
            {covered > 0 && (
                <Text>
                    A program has looked for faces and number plates in {countOf(covered)}, to cover them. It can miss
                    some, so look at every photo yourself. The originals stay as they are, and only you can download
                    them.
                </Text>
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
