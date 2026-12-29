import { Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import About from '@/components/dataset-page/About';
import Actions from '@/components/dataset-page/Actions';
import Content from '@/components/dataset-page/Content';
import Header from '@/components/dataset-page/Header';
import Notices from '@/components/dataset-page/Notices';
import OtherPrograms from '@/components/dataset-page/OtherPrograms';
import OtherWebsites from '@/components/dataset-page/OtherWebsites';
import OwnerControls from '@/components/dataset-page/OwnerControls';
import ShownIn from '@/components/dataset-page/ShownIn';
import Upload from '@/components/dataset-page/Upload';
import UsageTotals from '@/components/UsageTotals';
import AppLayout from '@/layouts/AppLayout';
import type { Dataset, Owner, Programs, Project, Uploads, VersionFile, Versions, Viewer } from '@/lib/dataset-page';
import type { PresentationEntry } from '@/lib/presentation';
import type { Totals } from '@/lib/usage';

interface Props {
    dataset: Dataset;
    project: Project;
    /** Where this person finds the dataset shown. */
    presentations: PresentationEntry[];
    viewer: Viewer;
    versions: Versions;
    file: VersionFile;
    uploads: Uploads;
    owner: Owner | null;
    programs: Programs | null;
    embed: string | null;
    usage: Totals;
}

export default function Show({
    dataset,
    project,
    presentations,
    viewer,
    versions,
    file,
    uploads,
    owner,
    programs,
    embed,
    usage,
}: Props) {
    return (
        <AppLayout>
            <Head title={dataset.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Header dataset={dataset} project={project} kind={file.map?.kind ?? null} />
                <Notices dataset={dataset} viewer={viewer} versions={versions} file={file} />
                <Content file={file} uploads={uploads} viewer={viewer} />
                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}
                <Actions dataset={dataset} viewer={viewer} />
                <UsageTotals datasetId={dataset.id} usage={usage} />
                <About dataset={dataset} file={file} versions={versions} />
                <ShownIn presentations={presentations} />
                <OtherPrograms programs={programs} />
                <OtherWebsites address={embed} title={dataset.title} />
                <Upload dataset={dataset} viewer={viewer} uploads={uploads} file={file} versions={versions} />
                <OwnerControls dataset={dataset} owner={owner} file={file} versions={versions} />
            </div>
        </AppLayout>
    );
}
