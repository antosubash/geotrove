import type { ShownVersion } from '@/lib/version';

interface Cited {
    title: string;
    owner: string;
    authors: string[];
    source_doi: string | null;
}

/** A DOI may hold characters that would end the address early. */
export function doiAddress(doi: string): string {
    return `https://doi.org/${encodeURIComponent(doi).replaceAll('%2F', '/')}`;
}

/** How to cite a version, or `null` for one that readers of the citation could not open. */
export function citation(
    dataset: Cited,
    version: Pick<ShownVersion, 'number' | 'released_at' | 'withdrawn_at' | 'address'>,
    platform: string,
): string | null {
    if (!version.released_at || version.withdrawn_at) {
        return null;
    }

    // Names may be written as "Lovelace, Ada".
    const authors = dataset.authors.join('; ') || dataset.owner;
    const year = new Date(version.released_at).getUTCFullYear();
    // The source has only its own files, so its DOI cannot stand for a corrected version.
    const source = dataset.source_doi ? `. Source: ${doiAddress(dataset.source_doi)}` : '';

    return `${authors} (${year}). ${dataset.title} (Version ${version.number}). ${platform}. ${version.address}${source}`;
}
