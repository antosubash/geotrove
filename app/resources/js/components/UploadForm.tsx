import { Button, Callout, Input, Link, Text, Textarea } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import type { Storage } from '@/components/StorageUse';
import UnfinishedUploads, { type Unfinished } from '@/components/UnfinishedUploads';
import { beforeBack } from '@/lib/back-button';
import { leavesPage } from '@/lib/leaves-page';
import { forget, recall, remember, type RememberedUpload } from '@/lib/remembered-upload';
import { giveUpUpload, startUpload, uploadFile, UploadStopped, type UploadLimit } from '@/lib/uploader';
import { CHANGES_WITH_A_VERSION } from '@/lib/version';

interface Props {
    datasetId: string;
    limit: UploadLimit;
    /** Nothing for someone who is not the owner. */
    storage: Storage | null;
    /** The files that the server still waits for. */
    unfinished: Unfinished[];
    /** People already have a version, so the next one needs a note on what has changed, and waits for its release. */
    isCorrection?: boolean;
    /** Which files it takes. */
    label?: string;
    accept?: string;
}

type State =
    | { step: 'choosing' }
    | { step: 'sending'; percent: number }
    | { step: 'cancelling' }
    | { step: 'cancelled' }
    | { step: 'stopped'; error: UploadStopped }
    | { step: 'done' };

export default function UploadForm({
    datasetId,
    limit,
    storage,
    unfinished,
    isCorrection = false,
    label = `Upload a ${isCorrection ? 'corrected ' : ''}GeoTIFF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON or CSV file`,
    accept = '.tif,.tiff,.gpkg,.zip,.geojson,.json,.csv,.parquet',
}: Props) {
    const [file, setFile] = useState<File | null>(null);
    const [changeNote, setChangeNote] = useState('');
    const [state, setState] = useState<State>({ step: 'choosing' });

    // Leaving the page stops the upload, or a second one could start for the same file.
    const left = useRef<AbortController>(null);
    useEffect(() => {
        const controller = new AbortController();
        left.current = controller;
        return () => controller.abort();
    }, []);

    /** Stops the upload that is running now, when the person asks for it. */
    const cancelling = useRef<AbortController>(null);

    const isSending = state.step === 'sending';
    const isBusy = isSending || state.step === 'cancelling';

    // Leaving stops the upload, or the removal of a cancelled one, without a word otherwise.
    useEffect(() => {
        if (!isBusy) return;
        // The browser words this question itself, for closing and reloading.
        const unload = (event: BeforeUnloadEvent) => event.preventDefault();
        window.addEventListener('beforeunload', unload);
        // Links inside the app do not unload anything, so they are asked about here.
        const leave = () => window.confirm('Your file is still uploading. Leave and stop the upload?');
        const stopAsking = router.on('before', (event) => {
            if (leavesPage(event.detail.visit, window.location.href) && !leave()) event.preventDefault();
        });
        // Back and Forward start no visit, so they are caught before Inertia hears of them.
        const here = { state: window.history.state as unknown, url: window.location.href };
        const stopGuarding = beforeBack(() => {
            if (window.location.href === here.url || leave()) return true;
            window.history.pushState(here.state, '', here.url);
            return false;
        });
        return () => {
            window.removeEventListener('beforeunload', unload);
            stopGuarding();
            stopAsking();
        };
    }, [isBusy]);

    const upload = async (file: File) => {
        setState({ step: 'sending', percent: 0 });
        const cancel = new AbortController();
        cancelling.current = cancel;
        let target: RememberedUpload | null = null;
        try {
            target = recall(datasetId, file);
            if (!target) {
                target = await startUpload(datasetId, file, limit, changeNote || undefined);
                remember(datasetId, file, target);
            }
            // Cancelled while the file was announced, which is not cut short: it would leave an upload that no one knows.
            cancel.signal.throwIfAborted();
            await uploadFile(file, target.versionId, target.partSize, {
                signal: AbortSignal.any([cancel.signal, left.current!.signal]),
                onProgress: (bytes) => {
                    if (!cancel.signal.aborted) {
                        setState({ step: 'sending', percent: Math.floor((bytes / file.size) * 100) });
                    }
                },
            });
            // The last answer can arrive just as the person cancels.
            cancel.signal.throwIfAborted();
            forget(datasetId, file);
            setChangeNote('');
            setState({ step: 'done' });
            // Shows the conversion that has now started.
            router.reload({ only: CHANGES_WITH_A_VERSION });
        } catch (error) {
            if (cancel.signal.aborted) {
                await remove(file, target);
                return;
            }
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

    /** Removes what a cancelled upload has stored, so that the same file or another can be sent at once. */
    const remove = async (file: File, target: RememberedUpload | null) => {
        setState({ step: 'cancelling' });
        try {
            if (target) await giveUpUpload(target.versionId);
            forget(datasetId, file);
            setState({ step: 'cancelled' });
        } catch (error) {
            if (!(error instanceof UploadStopped)) reportError(error);
            const stopped =
                error instanceof UploadStopped
                    ? error
                    : new UploadStopped('interrupted', 'Something went wrong in your browser.');
            // The file may have arrived in full before the request to remove it.
            if (stopped.reason === 'ended') forget(datasetId, file);
            setState({ step: 'stopped', error: stopped });
        }
        if (!left.current?.signal.aborted) router.reload({ only: CHANGES_WITH_A_VERSION });
    };

    const cancel = () => {
        if (!window.confirm('Cancel the upload? What has arrived is removed.')) return;
        if (isSending) {
            setState({ step: 'cancelling' });
            cancelling.current?.abort();
        } else if (file) {
            void remove(file, recall(datasetId, file));
        }
    };

    // Its note was sent when it was announced.
    const isAnnounced = file !== null && recall(datasetId, file) !== null;
    const canContinue = state.step === 'stopped' && isAnnounced;

    return (
        <form
            className="flex flex-col gap-4 self-stretch"
            onSubmit={(event) => {
                event.preventDefault();
                if (file) void upload(file);
            }}
        >
            {/* From when a file is chosen, the form itself says what is happening. If there is no room for it,
                giving up another upload may help. */}
            {((state.step === 'choosing' && !file) || (state.step === 'stopped' && !canContinue)) && (
                <UnfinishedUploads uploads={unfinished} canContinue />
            )}

            <Input
                type="file"
                label={label}
                description={`${isCorrection ? 'It becomes a new version, which others see once it is released. Earlier versions stay as they are. ' : ''}At most ${limit.max_size}.${room(storage)} Keep this page open while it uploads. If the upload stops, choose the same file again to continue.`}
                accept={accept}
                disabled={isBusy}
                onChange={(event) => {
                    setFile(event.target.files?.[0] ?? null);
                    setState({ step: 'choosing' });
                }}
            />

            {isCorrection && file && !isAnnounced && state.step !== 'done' && (
                <Textarea
                    label="What has changed?"
                    description="Everyone who can see the dataset reads this."
                    value={changeNote}
                    onChange={(event) => setChangeNote(event.target.value)}
                    maxLength={1000}
                    rows={3}
                    required
                />
            )}

            {state.step === 'sending' && <Text role="status">Uploading: {state.percent}%</Text>}
            {state.step === 'cancelling' && <Text role="status">Cancelling the upload…</Text>}
            {state.step === 'cancelled' && <Callout variant="success" heading="The upload was cancelled." />}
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

            <Button type="submit" variant="primary" disabled={!file || isBusy || state.step === 'done'}>
                {canContinue ? 'Continue' : 'Upload'}
            </Button>
            {(isSending || canContinue) && <Button onClick={cancel}>Cancel upload</Button>}
        </form>
    );
}

function room(storage: Storage | null) {
    return storage?.limit ? ` You have ${storage.left} of your ${storage.limit} of storage left.` : '';
}
