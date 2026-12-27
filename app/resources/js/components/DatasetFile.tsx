import { Button, Callout, Text } from '@fluxui-dev/react';
import { ArrowDownTrayIcon } from '@fluxui-dev/react/icons';
import { usePoll } from '@inertiajs/react';

export interface ReadyFile {
    id: string;
    name: string;
    size: string;
}

/** The newest version, as its owner follows it. */
export interface Latest {
    status: 'uploading' | 'converting' | 'ready' | 'failed';
    name: string;
    reason: string | null;
}

interface Props {
    file: ReadyFile | null;
    latest: Latest | null;
    /** Then the page says elsewhere why there is no file. */
    isWithdrawn: boolean;
}

/** The download of the newest ready file, and for the owner what is happening to a newer one. */
export default function DatasetFile({ file, latest, isWithdrawn }: Props) {
    return (
        <div className="flex flex-col items-start gap-4">
            {latest?.status === 'converting' && <Converting latest={latest} />}
            {latest?.status === 'failed' && (
                <Callout variant="danger" heading="The file could not be converted" className="self-stretch">
                    <Text className="wrap-anywhere">
                        {latest.name}: {latest.reason ?? 'Something went wrong on the server.'}
                    </Text>
                </Callout>
            )}

            {file ? (
                <>
                    <Text className="wrap-anywhere">
                        {file.name} · {file.size}
                    </Text>
                    {/* A plain link: the browser saves the file, which Inertia cannot. */}
                    <Button
                        href={`/versions/${file.id}/download`}
                        render={<a />}
                        variant="primary"
                        icon={ArrowDownTrayIcon}
                    >
                        Download
                    </Button>
                </>
            ) : (
                !latest && !isWithdrawn && <Text>There is no file to download yet.</Text>
            )}
        </div>
    );
}

/** Asks again until the conversion has ended. */
function Converting({ latest }: { latest: Latest }) {
    usePoll(5000, { only: ['file', 'withdrawn', 'map', 'latest'] });

    return (
        <Callout heading="Your file is being converted" className="self-stretch">
            <Text className="wrap-anywhere">
                {latest.reason ?? `${latest.name} has arrived. This page updates by itself.`}
            </Text>
        </Callout>
    );
}
