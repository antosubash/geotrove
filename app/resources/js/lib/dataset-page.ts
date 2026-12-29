/** The parts of the page of a dataset, as `handlers/dataset_page.rs` builds them: one prop with an object for each. */
import type { Details } from '@/components/DatasetDetails';
import type { Attachment, Latest, ReadyFile } from '@/components/DatasetFile';
import type { SeenBy } from '@/components/Openness';
import type { Grant, Invitation } from '@/components/Sharing';
import type { Storage } from '@/components/StorageUse';
import type { Unfinished } from '@/components/UnfinishedUploads';
import type { OpenVersion } from '@/components/WhatOpens';
import type { Withdrawal } from '@/components/Withdrawn';
import type { MapVersion } from '@/lib/dataset-map';
import type { AgreedAccess, Offered } from '@/lib/project';
import type { Review } from '@/lib/reviews';
import type { UploadLimit } from '@/lib/uploader';
import type { ShownVersion, Version } from '@/lib/version';

export type Dataset = {
    id: string;
    title: string;
    description: string;
    licence: string;
    owner: string;
    /** Only the owner is told. */
    open_to_assistants: boolean | null;
} & Details;

/** Only for those who may open its page. */
export type Project = { id: string; name: string } | null;

/** What this person is to the dataset. */
export interface Viewer {
    is_owner: boolean;
    can_edit: boolean;
    /** Nothing for those who keep no favourites, such as guests. */
    is_favourite: boolean | null;
    /** Whether this person can send the owner a message. */
    can_contact: boolean;
    /** For an administrator who gave a reason to see the dataset: when their hour ends. */
    opened_until: string | null;
    /** Whether this person decides whether everyone gets it. */
    reviews: boolean;
    /** Whether a map can start with this dataset. */
    can_map: boolean;
}

export interface Versions {
    /** The newest released one, or the one that the address names. */
    shown: ShownVersion | null;
    all: Version[];
    /** What a release opens, if this version waits for one and the visitor may give it. */
    to_release: OpenVersion | null;
    /** The group that has to look at it before that, if there is one. */
    reviewed_by: string | null;
    /** What the owner has last sent about this version. Only for those who may edit the dataset. */
    review: Review | null;
}

/** What the version on the page holds. */
export interface VersionFile {
    ready: ReadyFile | null;
    /** Set when this version was taken back. Only those who may edit the dataset are then given its content. */
    withdrawn: Withdrawal | null;
    attachments: Attachment[];
    map: MapVersion | null;
}

/** What uploading a file needs. The page of a collection of photos gets this part too. */
export interface Uploads {
    latest: Latest | null;
    /** What the owner stores altogether. Only the owner is told. */
    storage: Storage | null;
    /** Only those who may edit the dataset are told. */
    unfinished: Unfinished[];
    limit: UploadLimit;
}

/** Who else gets to see the dataset. Only the owner is given this part. */
export interface Owner {
    seen_by: SeenBy | null;
    /** What the owner agreed to, which the project may still narrow. */
    agreed_access: AgreedAccess | null;
    public_from: string | null;
    on_request: Offered | null;
    /** What waits for a review now, also a version, or else what they have last sent about this. */
    review: Review | null;
    grants: Grant[];
    groups: string[];
    invitations: Invitation[];
}

/** How other programs open the newest released version. */
export interface Programs {
    /** A map service of a raster, shapes with their attributes, or for older vector files only map tiles. */
    kind: 'raster' | 'features' | 'tiles';
    address: string;
    /** The levels of the map tiles. */
    zoom: [number, number] | null;
    needs_token: boolean;
}

export function newestReleased(versions: Versions): Version | undefined {
    return versions.all.find((version) => version.released_at);
}
