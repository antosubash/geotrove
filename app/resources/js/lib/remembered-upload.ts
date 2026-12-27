/** Remembers in this browser which file an unfinished upload belongs to, so that it can continue after the page was closed. */

export interface RememberedUpload {
    versionId: string;
    partSize: number;
}

// For browsers that refuse to store anything: the upload can then continue while the page stays open.
const openUploads = new Map<string, RememberedUpload>();

// A file that was changed since must not be mixed with the parts of the old one.
const keyOf = (datasetId: string, file: File) =>
    `upload:${JSON.stringify([datasetId, file.name, file.size, file.lastModified])}`;

export function remember(datasetId: string, file: File, upload: RememberedUpload): void {
    const key = keyOf(datasetId, file);
    openUploads.set(key, upload);
    try {
        localStorage.setItem(key, JSON.stringify(upload));
    } catch {
        // `openUploads` has it.
    }
}

export function recall(datasetId: string, file: File): RememberedUpload | null {
    const key = keyOf(datasetId, file);
    try {
        const stored = JSON.parse(localStorage.getItem(key) ?? 'null') as RememberedUpload | null;

        return stored ?? openUploads.get(key) ?? null;
    } catch {
        return openUploads.get(key) ?? null;
    }
}

export function forget(datasetId: string, file: File): void {
    const key = keyOf(datasetId, file);
    openUploads.delete(key);
    try {
        localStorage.removeItem(key);
    } catch {
        // Nothing was stored.
    }
}

/** For an upload that was discarded, so that its file starts anew. */
export function forgetVersion(versionId: string): void {
    for (const [key, upload] of openUploads) {
        if (upload.versionId === versionId) {
            openUploads.delete(key);
        }
    }
    try {
        for (const key of Object.keys(localStorage)) {
            if (key.startsWith('upload:') && localStorage.getItem(key)?.includes(JSON.stringify(versionId))) {
                localStorage.removeItem(key);
            }
        }
    } catch {
        // Nothing was stored.
    }
}
