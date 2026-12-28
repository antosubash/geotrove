import { msg } from './i18n';

export type Kind = 'edit' | 'share' | 'stop_sharing' | 'release' | 'publish' | 'delete';

export const kindNames: Record<Kind, string> = {
    edit: msg('Change details'),
    share: msg('Share'),
    stop_sharing: msg('Stop sharing'),
    release: msg('Release a version'),
    publish: msg('Make public'),
    delete: msg('Delete'),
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
    title: msg('Title'),
    description: msg('Description'),
    licence: msg('Licence'),
    authors: msg('Authors'),
    keywords: msg('Keywords'),
    covers_from: msg('Covers from'),
    covers_to: msg('Covers to'),
    source_url: msg('Source'),
    source_doi: msg('DOI'),
};
