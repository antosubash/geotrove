import type { MapVersion } from '@/lib/dataset-map';

/** What a map of a vector file has to say about shapes that it does not show at this zoom. */
export function missingShapes(
    {
        layers,
        complete_from,
    }: {
        layers: Pick<MapVersion['layers'][number], 'too_small' | 'skipped'>[];
        complete_from: MapVersion['complete_from'];
    },
    zoom: number,
): string[] {
    const notes: string[] = [];

    if (complete_from === null) {
        notes.push('Some shapes may be left out of this map, however far you zoom in. The download has them all.');
    } else if (Math.floor(zoom) < complete_from) {
        notes.push('Zoom in to see every shape.');
    }

    const counted = layers.reduce((sum, layer) => sum + (layer.too_small ?? 0), 0);
    if (counted > 0) {
        const shapes = counted === 1 ? '1 shape is' : `${counted} shapes are`;
        notes.push(`${shapes} too small to show on this map.`);
    } else if (layers.some((layer) => layer.too_small === null)) {
        notes.push('Very small shapes may not show on this map.');
    }

    const skipped = layers.reduce((sum, layer) => sum + (layer.skipped ?? 0), 0);
    if (skipped > 0) {
        const rows = skipped === 1 ? '1 row has' : `${skipped} rows have`;
        const are = skipped === 1 ? 'is' : 'are';
        notes.push(`${rows} no usable coordinates and ${are} not on the map.`);
    }

    return notes;
}
