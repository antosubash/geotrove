/** The part of the globe that a map shows, as the catalog's `bbox` takes it. */
export function areaOf(west: number, south: number, east: number, north: number): string {
    // A map that was dragged around the globe counts on past 180.
    const wrap = (longitude: number) => ((((longitude + 180) % 360) + 360) % 360) - 180;
    const all = east - west >= 360;
    // 180 wraps to -180, which as an eastern edge would turn the box inside out.
    const right = wrap(east) === -180 ? 180 : wrap(east);
    const clamp = (latitude: number) => Math.min(90, Math.max(-90, latitude));

    return [all ? -180 : wrap(west), clamp(south), all ? 180 : right, clamp(north)]
        .map((value) => Number(value.toFixed(4)))
        .join(',');
}

/** The corners that a map fits to show a `bbox`. */
export function boundsOfArea(bbox: string): [number, number, number, number] {
    const [west, south, east, north] = bbox.split(',').map(Number) as [number, number, number, number];

    // Across longitude 180 the map counts on past it.
    return [west, south, east < west ? east + 360 : east, north];
}
