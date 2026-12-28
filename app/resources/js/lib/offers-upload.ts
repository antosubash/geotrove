import type { Latest } from '@/components/DatasetFile';

/** Whether those who may edit a dataset get the upload form on its page. `latest` is the status of the newest version. */
export function offersUpload(latest: Latest['status'] | undefined) {
    // An unfinished upload is continued through the form.
    return latest !== 'importing' && latest !== 'converting';
}
