/** Whether the owner's dataset page has the upload form. `latest` is the status of the newest version. */
export function offersUpload(
    hasFile: boolean,
    latest: 'importing' | 'uploading' | 'converting' | 'ready' | 'failed' | undefined,
) {
    // An unfinished upload is continued through the form. Otherwise further versions are not offered yet.
    return latest === 'uploading' || (!hasFile && latest !== 'importing' && latest !== 'converting');
}
