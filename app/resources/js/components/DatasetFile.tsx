import { Button, Callout, Heading, Link, Text } from '@/components/ui';
import { ArrowDownTrayIcon } from '@heroicons/react/16/solid';
import { usePoll } from '@inertiajs/react';

import type { ReactNode } from 'react';

import type { Facts } from '@/lib/facts';
import PickColumns, { type TableColumns } from '@/components/PickColumns';
import { t } from '@/lib/i18n';
import { CHANGES_WITH_A_VERSION } from '@/lib/version';

export interface ReadyFile {
    id: string;
    kind: 'raster' | 'vector' | 'table';
    name: string;
    size: string;
    /** Its rows can be looked through. */
    has_table: boolean;
    uploaded_at: string;
    /** Missing while the file is not ready. */
    facts: Facts | null;
    /** One for each layer whose rows can also be downloaded as CSV, in the order of the layers. */
    exports: { geojson: boolean }[];
}

/** The newest version, as those who may edit the dataset follow it. */
export interface Latest {
    id: string;
    /** The columns to choose longitude and latitude from: of a failed conversion that wanted them, of a table, or of a map of
     * chosen columns. */
    points_from: TableColumns | null;
    status: 'importing' | 'uploading' | 'converting' | 'ready' | 'failed';
    /** Its files come from Zenodo and have not all arrived. */
    is_import: boolean;
    name: string;
    reason: string | null;
    /** Of an archive of photos: files that it held twice or the collection had already, and files of other types. */
    duplicates: number | null;
    skipped: number | null;
}

/** A file that came with the ready one. */
export interface Attachment {
    id: string;
    name: string;
    size: string;
}

interface Props {
    file: ReadyFile | null;
    attachments: Attachment[];
    latest: Latest | null;
    /** Then the page says elsewhere why there is no file. */
    isWithdrawn: boolean;
    /** Then the upload form below says what to do. */
    canUpload?: boolean;
    /** What else can be done with the file, beside its download. */
    children?: ReactNode;
}

/** The download of the version on the page, and for those who may edit the dataset what is happening to a newer one. */
export default function DatasetFile({ file, attachments, latest, isWithdrawn, canUpload, children }: Props) {
    return (
        <div className="flex flex-col items-start gap-4">
            {(latest?.status === 'importing' || latest?.status === 'converting') && <Waiting latest={latest} />}
            {latest?.status === 'failed' && (
                <Callout
                    variant="danger"
                    heading={
                        latest.is_import ? t('The import from Zenodo failed') : t('The file could not be converted')
                    }
                    className="self-stretch"
                >
                    <Text className="wrap-anywhere">
                        {latest.name}: {latest.reason ?? t('Something went wrong on the server.')}
                    </Text>
                </Callout>
            )}

            {latest?.status === 'failed' && latest.points_from && (
                <PickColumns key={latest.id} id={latest.id} from={latest.points_from} />
            )}
            {/* Closed, because most need nothing from this. A table is offered beside its own file only. Columns that
                were chosen can be wrong before the version is released, while the page still has the file before. */}
            {latest?.status === 'ready' &&
                latest.points_from &&
                (latest.points_from.chosen || latest.id === file?.id) && (
                    <details className="self-stretch text-sm">
                        <summary className="cursor-pointer py-1 font-medium text-zinc-800 dark:text-white">
                            {latest.points_from.chosen
                                ? t('Change the columns of longitude and latitude')
                                : t('Show this table on a map')}
                        </summary>
                        <div className="mt-2">
                            <PickColumns key={latest.id} id={latest.id} from={latest.points_from} />
                        </div>
                    </details>
                )}

            {file ? (
                <>
                    <Text className="wrap-anywhere">
                        {file.name} · {file.size}
                    </Text>
                    {/* A plain link: the browser saves the file, which Inertia cannot. */}
                    <div className="flex flex-wrap gap-3">
                        <Button
                            href={`/versions/${file.id}/download`}
                            render={<a />}
                            variant="primary"
                            icon={ArrowDownTrayIcon}
                        >
                            {t('Download')}
                        </Button>
                        {children}
                    </div>
                    {attachments.length > 0 && <Attachments attachments={attachments} />}
                </>
            ) : (
                !latest && !isWithdrawn && !canUpload && <Text>{t('There is no file to download yet.')}</Text>
            )}
        </div>
    );
}

function Attachments({ attachments }: { attachments: Attachment[] }) {
    return (
        <div className="self-stretch">
            <Heading level={2}>{t('Attachments')}</Heading>
            <ul className="mt-2 flex flex-col gap-1">
                {attachments.map((attachment) => (
                    <li key={attachment.id}>
                        <Text className="wrap-anywhere">
                            <Link href={`/attachments/${attachment.id}/download`} render={<a />}>
                                {attachment.name}
                            </Link>{' '}
                            · {attachment.size}
                        </Text>
                    </li>
                ))}
            </ul>
        </div>
    );
}

/** Asks again until the file is ready or has failed. */
function Waiting({ latest }: { latest: Latest }) {
    usePoll(5000, { only: CHANGES_WITH_A_VERSION });
    const isImporting = latest.status === 'importing';

    return (
        <Callout
            heading={isImporting ? t('Your files are being fetched from Zenodo') : t('Your file is being converted')}
            className="self-stretch"
        >
            <Text className="wrap-anywhere">
                {isImporting
                    ? t('You can leave this page. It updates by itself.')
                    : (latest.reason ?? t(':name has arrived. This page updates by itself.', { name: latest.name }))}
            </Text>
        </Callout>
    );
}
