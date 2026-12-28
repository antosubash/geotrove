import { Button, Callout, Text } from '@fluxui-dev/react';
import { usePoll } from '@inertiajs/react';

import { formats, t, tc } from '@/lib/i18n';
import type { Photos } from '@/lib/photos';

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
        <Callout heading={waiting > 0 ? t('Faces and number plates are being covered') : t('Faces and number plates')}>
            {waiting > 0 && <Waiting key={intervalOf(waiting)} waiting={waiting} total={waiting + covered} />}
            {covered > 0 && (
                <>
                    <Text>
                        {tc(
                            covered,
                            'A program has looked for faces and number plates in :count photo, to cover them.',
                            'A program has looked for faces and number plates in :count photos, to cover them.',
                        )}{' '}
                        {t(
                            'It can miss some, so look at every photo yourself. Others see a photo only once it is checked.',
                        )}
                        {isOwner && ` ${t('Only you can download the originals.')}`}
                    </Text>
                    <Text variant="strong">
                        {toCheck > 0
                            ? tc(
                                  toCheck,
                                  ':count photo still has to be checked.',
                                  ':count photos still have to be checked.',
                              )
                            : t('No photo is left to check.')}
                        {unsure > 0 &&
                            ` ${t('The program was unsure about :count of them.', { count: unsure.toLocaleString(formats()) })}`}
                    </Text>
                    <Button
                        href={`/datasets/${datasetId}/check`}
                        variant={toCheck > 0 ? 'primary' : undefined}
                        className="self-start"
                    >
                        {toCheck > 0 ? t('Check the photos') : t('Look at the checked photos')}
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
            {total === 1
                ? t('1 of 1 photo still waits.')
                : tc(waiting, ':count of :total photos still waits.', ':count of :total photos still wait.', {
                      total: total.toLocaleString(formats()),
                  })}{' '}
            {t('This page updates by itself, and you can close it.')}
        </Text>
    );
}
