import { Button, Heading, Link, Separator, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import AssistantAccess from '@/components/AssistantAccess';
import DatasetDetails, { type Details } from '@/components/DatasetDetails';
import DatasetFile, { type Attachment, type Latest, type ReadyFile } from '@/components/DatasetFile';
import DatasetMap from '@/components/DatasetMap';
import Openness, { type SeenBy } from '@/components/Openness';
import Sharing, { type Grant, type Invitation } from '@/components/Sharing';
import UploadForm from '@/components/UploadForm';
import WithdrawOrDelete from '@/components/WithdrawOrDelete';
import Withdrawn, { type Withdrawal } from '@/components/Withdrawn';
import AppLayout from '@/layouts/AppLayout';
import { offersUpload } from '@/lib/offers-upload';
import type { MapVersion } from '@/lib/dataset-map';
import type { UploadLimit } from '@/lib/uploader';

interface Props {
    dataset: {
        id: string;
        title: string;
        description: string;
        licence: string;
        owner: string;
        /** Only the owner is told. */
        open_to_assistants: boolean | null;
    } & Details;
    is_owner: boolean;
    /** Only for those who may open its page. */
    project: { id: string; name: string } | null;
    /** Only the owner is told. */
    seen_by: SeenBy | null;
    /** What the owner agreed to, which the project may still narrow. Only the owner is told. */
    agreed_access: 'shared' | 'public' | null;
    file: ReadyFile | null;
    /** Set when the newest file was taken back. Only those who may edit the dataset are then given it. */
    withdrawn: Withdrawal | null;
    attachments: Attachment[];
    map: MapVersion | null;
    latest: Latest | null;
    upload_limit: UploadLimit;
    grants: Grant[];
    invitations: Invitation[];
}

export default function Show({
    dataset,
    is_owner,
    project,
    seen_by,
    agreed_access,
    file,
    withdrawn,
    attachments,
    map,
    latest,
    upload_limit,
    grants,
    invitations,
}: Props) {
    const canUpload = is_owner && offersUpload(file !== null, latest?.status);

    return (
        <AppLayout>
            <Head title={dataset.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {dataset.title}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {dataset.owner} · {dataset.licence}
                    </Text>
                    {project && (
                        <Text className="wrap-anywhere">
                            Part of <Link href={`/projects/${project.id}`}>{project.name}</Link>
                        </Text>
                    )}
                </div>

                {withdrawn && <Withdrawn withdrawal={withdrawn} versionId={file?.id} canUndo={is_owner} />}
                {map && <DatasetMap key={map.version_id} version={map} />}
                {map && is_owner && (
                    <Button href={`/versions/${map.version_id}/style`} className="self-start">
                        Edit map style
                    </Button>
                )}

                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}

                <DatasetDetails details={dataset} />
                {is_owner && (
                    <Button href={`/datasets/${dataset.id}/edit`} className="self-start">
                        Edit details
                    </Button>
                )}

                <DatasetFile
                    file={file}
                    attachments={attachments}
                    latest={latest}
                    isWithdrawn={withdrawn !== null}
                    canUpload={canUpload}
                />
                {canUpload && (
                    <UploadForm
                        datasetId={dataset.id}
                        limit={upload_limit}
                        unfinished={latest?.status === 'uploading' ? latest.name : undefined}
                    />
                )}

                {is_owner && (
                    <>
                        <Separator />
                        <Openness datasetId={dataset.id} seenBy={seen_by ?? 'nobody'} agreed={agreed_access} />
                        <Separator />
                        <Sharing datasetId={dataset.id} grants={grants} invitations={invitations} />
                        <Separator />
                        <AssistantAccess datasetId={dataset.id} open={dataset.open_to_assistants ?? false} />
                        <Separator />
                        <WithdrawOrDelete dataset={dataset} versionId={withdrawn ? undefined : file?.id} />
                    </>
                )}
            </div>
        </AppLayout>
    );
}
