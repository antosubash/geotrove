/** Remembers in this browser which file an unfinished upload belongs to, so that it can continue after the page was closed. */

export interface RememberedUpload {
    versionId: string;
    partSize: number;
}

interface Entry extends RememberedUpload {
    file: string;
}

const keyOf = (datasetId: string) => `upload:${datasetId}`;

// A file that was changed since must not be mixed with the parts of the old one.
const identityOf = (file: File) => JSON.stringify([file.name, file.size, file.lastModified]);

export function remember(datasetId: string, file: File, upload: RememberedUpload): void {
    try {
        localStorage.setItem(keyOf(datasetId), JSON.stringify({ ...upload, file: identityOf(file) } satisfies Entry));
    } catch {
        // Without storage, the upload can still continue for as long as the page stays open.
    }
}

export function recall(datasetId: string, file: File): RememberedUpload | null {
    try {
        const entry = JSON.parse(localStorage.getItem(keyOf(datasetId)) ?? 'null') as Entry | null;

        return entry?.file === identityOf(file) ? { versionId: entry.versionId, partSize: entry.partSize } : null;
    } catch {
        return null;
    }
}

export function forget(datasetId: string): void {
    try {
        localStorage.removeItem(keyOf(datasetId));
    } catch {
        // Nothing was remembered.
    }
}
