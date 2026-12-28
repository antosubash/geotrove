import type { MapVersion } from '@/lib/dataset-map';
import { t, tc } from '@/lib/i18n';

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
        notes.push(t('Some shapes may be left out of this map, however far you zoom in. The download has them all.'));
    } else if (Math.floor(zoom) < complete_from) {
        notes.push(t('Zoom in to see every shape.'));
    }

    const counted = layers.reduce((sum, layer) => sum + (layer.too_small ?? 0), 0);
    if (counted > 0) {
        notes.push(
            tc(
                counted,
                ':count shape is too small to show on this map.',
                ':count shapes are too small to show on this map.',
            ),
        );
    } else if (layers.some((layer) => layer.too_small === null)) {
        notes.push(t('Very small shapes may not show on this map.'));
    }

    const skipped = layers.reduce((sum, layer) => sum + (layer.skipped ?? 0), 0);
    if (skipped > 0) {
        notes.push(
            tc(
                skipped,
                ':count row has no usable coordinates and is not on the map.',
                ':count rows have no usable coordinates and are not on the map.',
            ),
        );
    }

    return notes;
}
