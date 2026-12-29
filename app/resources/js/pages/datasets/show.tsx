import { Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import About from '@/components/dataset-page/About';
import Actions from '@/components/dataset-page/Actions';
import Content from '@/components/dataset-page/Content';
import Header from '@/components/dataset-page/Header';
import Notices from '@/components/dataset-page/Notices';
import OtherPrograms from '@/components/dataset-page/OtherPrograms';
import OwnerControls from '@/components/dataset-page/OwnerControls';
import Upload from '@/components/dataset-page/Upload';
import AppLayout from '@/layouts/AppLayout';
import type { Dataset, Owner, Programs, Project, Uploads, VersionFile, Versions, Viewer } from '@/lib/dataset-page';

interface Props {
    dataset: Dataset;
    project: Project;
    viewer: Viewer;
    versions: Versions;
    file: VersionFile;
    uploads: Uploads;
    owner: Owner | null;
    programs: Programs | null;
}

export default function Show({ dataset, project, viewer, versions, file, uploads, owner, programs }: Props) {
    return (
        <AppLayout>
            <Head title={dataset.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Header dataset={dataset} project={project} />
                <Notices dataset={dataset} viewer={viewer} versions={versions} file={file} />
                <Content file={file} uploads={uploads} viewer={viewer} />
                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}
                <Actions dataset={dataset} viewer={viewer} />
                <About dataset={dataset} file={file} versions={versions} />
                <OtherPrograms programs={programs} />
                <Upload dataset={dataset} viewer={viewer} uploads={uploads} file={file} versions={versions} />
                <OwnerControls dataset={dataset} owner={owner} file={file} versions={versions} />
            </div>
        </AppLayout>
    );
}
