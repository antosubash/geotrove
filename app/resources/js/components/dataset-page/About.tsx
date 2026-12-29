import { usePage } from '@inertiajs/react';

import DatasetDetails from '@/components/DatasetDetails';
import FileFacts from '@/components/FileFacts';
import Fold from '@/components/Fold';
import VersionList, { AboutVersion } from '@/components/Versions';
import { citation } from '@/lib/cite';
import type { Dataset, VersionFile, Versions } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

interface Props {
    dataset: Dataset;
    file: VersionFile;
    versions: Versions;
}

/** The details of the dataset, and how to cite the version on the page. */
export default function About({ dataset, file, versions }: Props) {
    const {
        props: { name: platform },
    } = usePage();
    const version = versions.shown;

    // With no version there is at most a line or two, which needs no folding.
    if (!version) return <DatasetDetails details={dataset} />;

    return (
        <Fold label={t('Details, citation and versions')}>
            <DatasetDetails details={dataset} />
            {file.ready && <FileFacts file={file.ready} />}
            <AboutVersion version={version} citation={citation(dataset, version, platform)} />
            {versions.all.length > 1 && (
                <VersionList datasetId={dataset.id} versions={versions.all} current={version.number} />
            )}
        </Fold>
    );
}
