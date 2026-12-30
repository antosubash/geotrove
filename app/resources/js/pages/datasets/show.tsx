import { Text } from '@/components/ui';
import { Head } from '@inertiajs/react';
import { useState } from 'react';

import About from '@/components/dataset-page/About';
import Actions, { UseInMap } from '@/components/dataset-page/Actions';
import Header from '@/components/dataset-page/Header';
import Notices from '@/components/dataset-page/Notices';
import OtherPrograms from '@/components/dataset-page/OtherPrograms';
import OtherWebsites from '@/components/dataset-page/OtherWebsites';
import OwnerControls from '@/components/dataset-page/OwnerControls';
import ShownIn from '@/components/dataset-page/ShownIn';
import Upload from '@/components/dataset-page/Upload';
import DatasetFile from '@/components/DatasetFile';
import DatasetMap from '@/components/DatasetMap';
import UsageTotals from '@/components/UsageTotals';
import AppLayout, { MenuButton } from '@/layouts/AppLayout';
import type { Dataset, Owner, Programs, Project, Uploads, VersionFile, Versions, Viewer } from '@/lib/dataset-page';
import { offersUpload } from '@/lib/offers-upload';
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
    const { ready, map } = file;
    // Where the legend goes on a phone, whose map has no room for it.
    const [legend, setLegend] = useState<HTMLElement | null>(null);
    const page = (
        <>
            <Notices dataset={dataset} viewer={viewer} versions={versions} file={file} />
            <Header dataset={dataset} project={project} kind={ready?.kind ?? map?.kind ?? null} />
            <DatasetFile
                file={ready}
                attachments={file.attachments}
                latest={uploads.latest}
                isWithdrawn={file.withdrawn !== null}
                canUpload={viewer.can_edit && offersUpload(uploads.latest?.status)}
            >
                {viewer.can_map && <UseInMap dataset={dataset} />}
            </DatasetFile>
            {map && <div ref={setLegend} className="flex flex-col gap-4 empty:hidden" />}
            {dataset.description && <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>}
            <Actions dataset={dataset} viewer={viewer} file={file} />
            <UsageTotals datasetId={dataset.id} usage={usage} />
            <ShownIn presentations={presentations} />
        </>
    );
    const parts = (
        <>
            <About dataset={dataset} file={file} versions={versions} />
            <OtherPrograms programs={programs} />
            <OtherWebsites address={embed} title={dataset.title} />
            <Upload dataset={dataset} viewer={viewer} uploads={uploads} file={file} versions={versions} />
            <OwnerControls dataset={dataset} owner={owner} file={file} versions={versions} />
        </>
    );

    if (!map) {
        return (
            <AppLayout>
                <Head title={dataset.title} />
                <div className="flex max-w-3xl flex-col gap-6">
                    {page}
                    {parts}
                </div>
            </AppLayout>
        );
    }

    return (
        <AppLayout
            top={<MenuButton />}
            map={<DatasetMap key={map.version_id} version={map} filling legendIn={legend} />}
        >
            <Head title={dataset.title} />
            <div className="flex flex-col gap-6">
                {page}
                <div className="divide-y divide-zinc-200 border-y border-zinc-200 dark:divide-zinc-700 dark:border-zinc-700">
                    {parts}
                </div>
            </div>
        </AppLayout>
    );
}
