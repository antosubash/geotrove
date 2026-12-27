import { Button, Callout, Input, Link, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import { forget, recall, remember } from '@/lib/remembered-upload';
import { startUpload, uploadFile, UploadStopped, type UploadLimit } from '@/lib/uploader';

interface Props {
    datasetId: string;
    limit: UploadLimit;
}

type State =
    | { step: 'choosing' }
    | { step: 'sending'; percent: number }
    | { step: 'stopped'; error: UploadStopped }
    | { step: 'done' };

export default function UploadForm({ datasetId, limit }: Props) {
    const [file, setFile] = useState<File | null>(null);
    const [state, setState] = useState<State>({ step: 'choosing' });

    const upload = async (file: File) => {
        setState({ step: 'sending', percent: 0 });
        try {
            let target = recall(datasetId, file);
            if (!target) {
                target = await startUpload(datasetId, file, limit);
                remember(datasetId, file, target);
            }
            await uploadFile(file, target.versionId, target.partSize, {
                onProgress: (bytes) => setState({ step: 'sending', percent: Math.floor((bytes / file.size) * 100) }),
            });
            forget(datasetId);
            setState({ step: 'done' });
        } catch (error) {
            if (!(error instanceof UploadStopped)) {
                throw error;
            }
            if (error.reason === 'ended') {
                forget(datasetId);
            }
            setState({ step: 'stopped', error });
        }
    };

    const isSending = state.step === 'sending';
    const canContinue =
        state.step === 'stopped' && (state.error.reason === 'interrupted' || state.error.reason === 'signed-out');

    return (
        <form
            className="mt-8 flex flex-col gap-4"
            onSubmit={(event) => {
                event.preventDefault();
                if (file) void upload(file);
            }}
        >
            <Input
                type="file"
                label="Upload a GeoTIFF or GeoPackage"
                description={`At most ${limit.max_size}. If the upload stops, choose the same file again to continue.`}
                accept=".tif,.tiff,.gpkg"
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
                            in a new tab, then continue here.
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
