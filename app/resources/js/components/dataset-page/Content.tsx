import { Button } from '@fluxui-dev/react';

import DatasetFile from '@/components/DatasetFile';
import DatasetMap from '@/components/DatasetMap';
import type { Uploads, VersionFile, Viewer } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';
import { offersUpload } from '@/lib/offers-upload';

interface Props {
    file: VersionFile;
    uploads: Uploads;
    viewer: Viewer;
}

/** The download, the map, and the ways into the data. */
export default function Content({ file, uploads, viewer }: Props) {
    const { ready, map } = file;

    return (
        <>
            <DatasetFile
                file={ready}
                attachments={file.attachments}
                latest={uploads.latest}
                isWithdrawn={file.withdrawn !== null}
                canUpload={viewer.can_edit && offersUpload(uploads.latest?.status)}
            />
            {map && <DatasetMap key={map.version_id} version={map} />}
            {(ready?.has_table || (map && viewer.can_edit)) && (
                <div className="flex flex-wrap gap-3">
                    {ready?.has_table && <Button href={`/versions/${ready.id}/rows`}>{t('Look at the table')}</Button>}
                    {map && viewer.can_edit && (
                        <Button href={`/versions/${map.version_id}/style`}>{t('Edit map style')}</Button>
                    )}
                </div>
            )}
        </>
    );
}
