import type { Latest } from '@/components/DatasetFile';

/** Whether the owner's dataset page has the upload form. `latest` is the status of the newest version. */
export function offersUpload(latest: Latest['status'] | undefined) {
    // An unfinished upload is continued through the form.
    return latest !== 'importing' && latest !== 'converting';
}
