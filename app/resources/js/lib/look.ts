/** The colours of a raster as its fields show them, and as its tiles are asked for. */

import type { Look } from '@/lib/dataset-map';

/** Six digits are enough to read, unless both ends would then look the same. */
export function fieldsFor({ min, max }: { min: number; max: number }): { min: string; max: string } {
    const short = { min: rounded(min), max: rounded(max) };

    return short.min === short.max && min !== max ? { min: String(min), max: String(max) } : short;
}

/** What the fields ask for, or `null` if they cannot be used. An untouched field keeps its exact value. */
export function lookFrom(applied: Look, fields: { min: string; max: string }): Look | null {
    const shown = fieldsFor(applied);
    const min = fields.min === shown.min ? applied.min : Number(fields.min);
    const max = fields.max === shown.max ? applied.max : Number(fields.max);
    const unchanged = min === applied.min && max === applied.max;
    const usable = fields.min !== '' && fields.max !== '' && (unchanged || min < max);

    return usable ? { min, max, ramp: applied.ramp } : null;
}

function rounded(value: number): string {
    return String(Number(value.toPrecision(6)));
}
