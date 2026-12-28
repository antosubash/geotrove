export type Kind = 'edit' | 'share' | 'stop_sharing' | 'release' | 'publish' | 'delete';

export const kindNames: Record<Kind, string> = {
    edit: 'Change details',
    share: 'Share',
    stop_sharing: 'Stop sharing',
    release: 'Release a version',
    publish: 'Make public',
    delete: 'Delete',
};

export type DetailName =
    | 'title'
    | 'description'
    | 'licence'
    | 'keywords'
    | 'authors'
    | 'covers_from'
    | 'covers_to'
    | 'source_url'
    | 'source_doi';

/** In the order of the dataset page. */
export const detailNames: Record<DetailName, string> = {
    title: 'Title',
    description: 'Description',
    licence: 'Licence',
    authors: 'Authors',
    keywords: 'Keywords',
    covers_from: 'Covers from',
    covers_to: 'Covers to',
    source_url: 'Source',
    source_doi: 'DOI',
};
