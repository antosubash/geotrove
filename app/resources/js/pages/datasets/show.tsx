import { Heading, Separator, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import DatasetFile, { type Latest, type ReadyFile } from '@/components/DatasetFile';
import Sharing, { type Grant } from '@/components/Sharing';
import UploadForm from '@/components/UploadForm';
import AppLayout from '@/layouts/AppLayout';
import type { UploadLimit } from '@/lib/uploader';

interface Props {
    dataset: { id: string; title: string; description: string; licence: string; owner: string };
    is_owner: boolean;
    file: ReadyFile | null;
    latest: Latest | null;
    upload_limit: UploadLimit;
    grants: Grant[];
}

export default function Show({ dataset, is_owner, file, latest, upload_limit, grants }: Props) {
    // Further versions of a dataset are not offered yet, so the form is only there while there is no good file.
    const canUpload = is_owner && !file && latest?.status !== 'converting';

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
                </div>

                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}

                <DatasetFile file={file} latest={latest} />
                {canUpload && <UploadForm datasetId={dataset.id} limit={upload_limit} />}

                {is_owner && (
                    <>
                        <Separator />
                        <Sharing datasetId={dataset.id} grants={grants} />
                    </>
                )}
            </div>
        </AppLayout>
    );
}
