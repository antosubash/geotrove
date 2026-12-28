/** What the server says about the photos of a collection. */

import { formats, msg, t, tc } from '@/lib/i18n';

export interface Photo {
    id: string;
    name: string;
    /** What the camera's clock showed, without a time zone. */
    taken_at: string | null;
    /** Degrees from north. */
    direction: number | null;
    licence: string | null;
    state: 'waiting' | 'cleaned' | 'checked';
    withheld: boolean;
    /** Whether the original is still there. */
    original: boolean;
    /** Which copies of the photo are shown. Covering makes new ones. */
    run: string | null;
}

export interface PhotoPoints {
    type: 'FeatureCollection';
    features: { type: 'Feature'; geometry: { type: 'Point'; coordinates: [number, number] }; properties: Photo }[];
}

/** Some photos of a longer list. */
export interface PhotoList {
    count: number;
    photos: { id: string; name: string; run: string | null; taken_at: string | null; reason: string | null }[];
}

/** Why a person should look at a covered photo first. */
export type Doubt =
    | 'low_score'
    | 'person_without_face'
    | 'vehicle_without_plate'
    | 'small_face'
    | 'cut_off_face'
    | 'too_large';

export interface Photos {
    /** When any of them changed last. */
    changed_at: string | null;
    placed: number;
    unplaced: PhotoList;
    failed: PhotoList;
    /** How many still show faces and number plates, and in how many a program has covered those it found. */
    waiting: number;
    covered: number;
    /** How many of the covered ones nobody has checked or withheld, and how many of those a program was unsure about. */
    to_check: number;
    unsure: number;
}

const DOUBTS: Record<Doubt, string> = {
    low_score: msg('something is covered that may be neither a face nor a number plate'),
    person_without_face: msg('there is a person, but no face was found'),
    vehicle_without_plate: msg('there is a vehicle, but no number plate was found'),
    small_face: msg('a face is very small'),
    cut_off_face: msg('a face is cut off at the edge'),
    too_large: msg('something that may be a face or a number plate fills much of the photo and is not covered'),
};

/** Only the owner is told the names of the files. Anyone else tells photos apart by the end of the id. */
export function named<T extends { id: string; name: string | null }>(photos: T[]): (T & { name: string })[] {
    return photos.map((photo) => ({ ...photo, name: photo.name ?? t('Photo :id', { id: photo.id.slice(-4) }) }));
}

/** The reasons as one sentence. */
export function doubts(reasons: Doubt[]): string {
    const text = reasons.map((reason) => t(DOUBTS[reason])).join('; ');

    return text && `${text[0]!.toUpperCase()}${text.slice(1)}.`;
}

/** Where a copy of a photo is. It changes with the copies, or an open page would go on showing an uncovered one. */
export function addressOf({ id, run }: { id: string; run: string | null }, size: 'small' | 'medium' | 'full'): string {
    return `/images/${id}/${size}?${new URLSearchParams({ run: run ?? '' })}`;
}

/** West, south, east and north, or `null` without any photo. */
export function boundsOf({ features }: PhotoPoints): [number, number, number, number] | null {
    if (features.length === 0) {
        return null;
    }
    const bounds: [number, number, number, number] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const { geometry } of features) {
        const [longitude, latitude] = geometry.coordinates;
        bounds[0] = Math.min(bounds[0], longitude);
        bounds[1] = Math.min(bounds[1], latitude);
        bounds[2] = Math.max(bounds[2], longitude);
        bounds[3] = Math.max(bounds[3], latitude);
    }

    return bounds;
}

/** The photos inside what a map shows, whose longitudes can lie beyond 180 once it was moved around the world. */
export function photosIn(
    { features }: PhotoPoints,
    [west, south, east, north]: [number, number, number, number],
): Photo[] {
    return (
        features
            .filter(({ geometry }) => {
                const [longitude, latitude] = geometry.coordinates;
                const eastOfTheLeftEdge = (((longitude - west) % 360) + 360) % 360;

                return latitude >= south && latitude <= north && eastOfTheLeftEdge <= east - west;
            })
            .map((feature) => feature.properties)
            // The server gives them in no order that a reader would know.
            .sort((one, other) => one.name.localeCompare(other.name, undefined, { numeric: true }))
    );
}

/** The camera's clock as it was, in whatever time zone that is. */
export function takenAt(clock: string): string {
    // `Z` and `UTC` together keep the hours as they are.
    const moment = new Date(`${clock}Z`);

    return Number.isNaN(moment.getTime())
        ? clock
        : moment.toLocaleString(formats(), { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
}

const POINTS = [
    msg('north'),
    msg('north-east'),
    msg('east'),
    msg('south-east'),
    msg('south'),
    msg('south-west'),
    msg('west'),
    msg('north-west'),
];

export function facing(degrees: number): string {
    return t(POINTS[Math.round((((degrees % 360) + 360) % 360) / 45) % 8]!);
}

/** `1 photo`, `2 photos`. */
export function photos(count: number): string {
    return tc(count, ':count photo', ':count photos');
}
