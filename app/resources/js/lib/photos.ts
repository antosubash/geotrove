/** What the server says about the photos of a collection. */

export interface Photo {
    id: string;
    name: string;
    /** What the camera's clock showed, without a time zone. */
    taken_at: string | null;
    /** Degrees from north. */
    direction: number | null;
    licence: string | null;
}

export interface PhotoPoints {
    type: 'FeatureCollection';
    features: { type: 'Feature'; geometry: { type: 'Point'; coordinates: [number, number] }; properties: Photo }[];
}

/** Some photos of a longer list. */
export interface PhotoList {
    count: number;
    photos: { id: string; name: string; taken_at: string | null; reason: string | null }[];
}

export interface Photos {
    /** When any of them changed last. */
    changed_at: string | null;
    placed: number;
    unplaced: PhotoList;
    failed: PhotoList;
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
        : moment.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
}

const POINTS = ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west'];

export function facing(degrees: number): string {
    return POINTS[Math.round((((degrees % 360) + 360) % 360) / 45) % 8]!;
}

/** `1 photo`, `2 photos`. */
export function photos(count: number): string {
    return `${count.toLocaleString()} ${count === 1 ? 'photo' : 'photos'}`;
}
