import Fold from '@/components/Fold';
import UnfinishedUploads from '@/components/UnfinishedUploads';
import UploadForm from '@/components/UploadForm';
import {
    type Dataset,
    newestReleased,
    type Uploads,
    type VersionFile,
    type Versions,
    type Viewer,
} from '@/lib/dataset-page';
import { t } from '@/lib/i18n';
import { offersUpload } from '@/lib/offers-upload';

interface Props {
    dataset: Dataset;
    viewer: Viewer;
    uploads: Uploads;
    file: VersionFile;
    versions: Versions;
}

/** The form for a new file, or while there is none to offer, the uploads that can still be given up. */
export default function Upload({ dataset, viewer, uploads, file, versions }: Props) {
    const { latest, unfinished } = uploads;
    if (!viewer.can_edit || !offersUpload(latest?.status)) {
        return <UnfinishedUploads uploads={unfinished} canContinue={false} />;
    }

    return (
        // Open while there is no file yet, or one has not arrived, or the last one could not be converted.
        <Fold
            label={t('Upload a corrected file')}
            open={!file.ready || unfinished.length > 0 || latest?.status === 'failed'}
        >
            <UploadForm
                datasetId={dataset.id}
                limit={uploads.limit}
                storage={uploads.storage}
                unfinished={unfinished}
                isCorrection={newestReleased(versions) !== undefined}
            />
        </Fold>
    );
}
