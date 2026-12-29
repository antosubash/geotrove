import { Separator } from '@fluxui-dev/react';

import AssistantAccess from '@/components/AssistantAccess';
import Fold from '@/components/Fold';
import Openness from '@/components/Openness';
import Sharing from '@/components/Sharing';
import WithdrawOrDelete from '@/components/WithdrawOrDelete';
import type { Dataset, Owner, VersionFile, Versions } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

interface Props {
    dataset: Dataset;
    owner: Owner | null;
    file: VersionFile;
    versions: Versions;
}

/** Who may see the dataset, and taking it back. Nothing for anyone but its owner. */
export default function OwnerControls({ dataset, owner, file, versions }: Props) {
    if (!owner) return null;

    const version = versions.shown;
    // Only a released version that is not withdrawn yet can be withdrawn.
    const canDeleteOnly = file.withdrawn !== null || !version?.released_at;

    return (
        <>
            <Separator />
            <Openness
                datasetId={dataset.id}
                seenBy={owner.seen_by ?? 'nobody'}
                agreed={owner.agreed_access}
                publicFrom={owner.public_from}
                onRequest={owner.on_request}
                // The version on the page shows its own.
                review={owner.review?.id === versions.review?.id ? null : owner.review}
            />
            <Separator />
            <Fold label={t('Share with people')}>
                <Sharing
                    datasetId={dataset.id}
                    grants={owner.grants}
                    groups={owner.groups}
                    invitations={owner.invitations}
                />
            </Fold>
            <Separator />
            <AssistantAccess datasetId={dataset.id} open={dataset.open_to_assistants ?? false} />
            <Separator />
            <Fold label={canDeleteOnly ? t('Delete') : t('Withdraw or delete')}>
                <WithdrawOrDelete
                    dataset={dataset}
                    versionId={canDeleteOnly ? undefined : file.ready?.id}
                    number={version?.number}
                />
            </Fold>
        </>
    );
}
