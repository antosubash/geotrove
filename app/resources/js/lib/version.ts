/** A version as the page of its dataset lists it. */
export interface Version {
    number: number;
    /** Not known of a withdrawn version, except to those who may edit the dataset. The note and checksum neither. */
    name: string | null;
    size: string | null;
    /** `null` while the version waits for someone to release it. Only those who may edit the dataset see it then. */
    released_at: string | null;
    withdrawn_at: string | null;
    change_note: string | null;
    checksum: string | null;
}

/** The version that the page shows, with its own address, which never changes. */
export type ShownVersion = Version & { address: string };

/** What to ask for again while a new version is on its way. */
export const CHANGES_WITH_A_VERSION = [
    'file',
    'withdrawn',
    'attachments',
    'map',
    'photos',
    'latest',
    'version',
    'versions',
    'to_release',
    'storage',
    'unfinished',
];
