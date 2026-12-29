import { Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AskForAccess from '@/components/AskForAccess';
import CopyLink from '@/components/CopyLink';
import DatasetDetails from '@/components/DatasetDetails';
import { type ListedDataset, KINDS } from '@/components/DatasetList';
import Header from '@/components/dataset-page/Header';
import VersionList, { AboutVersion } from '@/components/Versions';
import Withdrawn from '@/components/Withdrawn';
import AppLayout from '@/layouts/AppLayout';
import type { Asking } from '@/lib/access-requests';
import { citation } from '@/lib/cite';
import type { Dataset } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';
import type { ShownVersion } from '@/lib/version';

/** A version without its file name, its note and its checksum, which only those learn who can open the dataset. */
type FoundVersion = Pick<ShownVersion, 'number' | 'size' | 'released_at' | 'withdrawn_at' | 'address'>;

interface Props {
    dataset: Omit<Dataset, 'open_to_assistants'> & { kind: 'data' | 'images' };
    /** Of the newest version, unless that is withdrawn. */
    kind: ListedDataset['kind'];
    /** Empty for a collection of photos. */
    versions: { shown: FoundVersion | null; all: FoundVersion[] };
    asking: Asking;
    /** Whom the institute says to ask. */
    contact: string | null;
}

/** The page of a dataset for someone who can find it but not open it. */
export default function Found({ dataset, kind, versions, asking, contact }: Props) {
    const {
        url,
        props: { name: platform },
    } = usePage();
    const shown = versions.shown && withoutFile(versions.shown);
    const facts = [kind && t(KINDS[kind]), shown?.size].filter(Boolean).join(' · ');

    return (
        <AppLayout>
            <Head title={dataset.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Header dataset={dataset} project={null} />
                <AskForAccess
                    datasetId={dataset.id}
                    isCollection={dataset.kind === 'images'}
                    asking={asking}
                    contact={contact}
                />
                {shown?.withdrawn_at && (
                    <Withdrawn
                        withdrawal={{ at: shown.withdrawn_at, reason: null }}
                        number={shown.number}
                        canUndo={false}
                    />
                )}
                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}
                {facts && <Text>{facts}</Text>}
                <DatasetDetails details={dataset} />
                <div className="flex flex-wrap gap-3">
                    <CopyLink path={url.split('?')[0]!} />
                </div>
                {shown && <AboutVersion version={shown} citation={citation(dataset, shown, platform)} />}
                {versions.all.length > 1 && (
                    <VersionList
                        datasetId={dataset.id}
                        versions={versions.all.map(withoutFile)}
                        current={shown?.number}
                    />
                )}
            </div>
        </AppLayout>
    );
}

function withoutFile(version: FoundVersion): ShownVersion {
    return { ...version, name: null, change_note: null, checksum: null };
}
