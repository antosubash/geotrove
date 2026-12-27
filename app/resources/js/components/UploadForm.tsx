import { Button, Callout, Input, Link, Text } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import type { Storage } from '@/components/StorageUse';
import UnfinishedUploads, { type Unfinished } from '@/components/UnfinishedUploads';
import { forget, recall, remember } from '@/lib/remembered-upload';
import { startUpload, uploadFile, UploadStopped, type UploadLimit } from '@/lib/uploader';

interface Props {
    datasetId: string;
    limit: UploadLimit;
    /** Nothing for someone who is not the owner. */
    storage: Storage | null;
    /** The files that the server still waits for. */
    unfinished: Unfinished[];
    /** Which files it takes. */
    label?: string;
    accept?: string;
}

type State =
    | { step: 'choosing' }
    | { step: 'sending'; percent: number }
    | { step: 'stopped'; error: UploadStopped }
    | { step: 'done' };

export default function UploadForm({
    datasetId,
    limit,
    storage,
    unfinished,
    label = 'Upload a GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file',
    accept = '.tif,.tiff,.gpkg,.zip,.geojson,.json,.csv,.parquet',
}: Props) {
    const [file, setFile] = useState<File | null>(null);
    const [state, setState] = useState<State>({ step: 'choosing' });

    // Leaving the page stops the upload, or a second one could start for the same file.
    const left = useRef<AbortController>(null);
    useEffect(() => {
        const controller = new AbortController();
        left.current = controller;
        return () => controller.abort();
    }, []);

    const upload = async (file: File) => {
        setState({ step: 'sending', percent: 0 });
        try {
            let target = recall(datasetId, file);
            if (!target) {
                target = await startUpload(datasetId, file, limit);
                remember(datasetId, file, target);
            }
            await uploadFile(file, target.versionId, target.partSize, {
                signal: left.current?.signal,
                onProgress: (bytes) =>
                    setState({
                        step: 'sending',
                        percent: Math.floor((bytes / file.size) * 100),
                    }),
            });
            forget(datasetId, file);
            setState({ step: 'done' });
            // Shows the conversion that has now started.
            router.reload({ only: ['file', 'withdrawn', 'map', 'photos', 'latest', 'storage', 'unfinished'] });
        } catch (error) {
            if (left.current?.signal.aborted) {
                return;
            }
            if (!(error instanceof UploadStopped)) {
                reportError(error);
                setState({
                    step: 'stopped',
                    error: new UploadStopped('interrupted', 'Something went wrong in your browser.'),
                });
                return;
            }
            if (error.reason === 'ended') {
                forget(datasetId, file);
            }
            if (error.reason === 'refused') {
                // Another upload may have started since the page was opened.
                router.reload({ only: ['unfinished', 'storage'] });
            }
            setState({ step: 'stopped', error });
        }
    };

    const isSending = state.step === 'sending';
    const canContinue = state.step === 'stopped' && file !== null && recall(datasetId, file) !== null;

    return (
        <form
            className="flex flex-col gap-4 self-stretch"
            onSubmit={(event) => {
                event.preventDefault();
                if (file) void upload(file);
            }}
        >
            {/* From when a file is chosen, the form itself says what is happening. If there is no room for it, a
                discarded upload may help. */}
            {((state.step === 'choosing' && !file) || (state.step === 'stopped' && !canContinue)) && (
                <UnfinishedUploads uploads={unfinished} canContinue />
            )}

            <Input
                type="file"
                label={label}
                description={`At most ${limit.max_size}.${room(storage)} Keep this page open while it uploads. If the upload stops, choose the same file again to continue.`}
                accept={accept}
                disabled={isSending}
                onChange={(event) => {
                    setFile(event.target.files?.[0] ?? null);
                    setState({ step: 'choosing' });
                }}
            />

            {state.step === 'sending' && <Text role="status">Uploading: {state.percent}%</Text>}
            {state.step === 'done' && <Callout variant="success" heading="Your file has been uploaded." />}
            {state.step === 'stopped' && (
                <Callout variant="danger" heading={state.error.message}>
                    {state.error.reason === 'signed-out' && (
                        <Text>
                            <Link href="/login" target="_blank">
                                Sign in
                            </Link>{' '}
                            in a new tab, then come back here.
                        </Text>
                    )}
                </Callout>
            )}

            <Button type="submit" variant="primary" disabled={!file || isSending || state.step === 'done'}>
                {canContinue ? 'Continue' : 'Upload'}
            </Button>
        </form>
    );
}

function room(storage: Storage | null) {
    return storage?.limit ? ` You have ${storage.left} of your ${storage.limit} of storage left.` : '';
}
