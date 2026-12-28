/** What the server says about the contents of a file. */
export interface RasterFacts {
    crs: string;
    width: number;
    height: number;
    /** Across and down, in the units of `crs`. */
    pixel_size: [number, number];
    bands: number;
}

export interface VectorFacts {
    layer_count: number;
    layers: {
        name: string;
        geometry: 'point' | 'line' | 'polygon' | 'mixed';
        crs: string;
        rows: number;
        column_count: number;
        columns: { name: string; type: string }[];
    }[];
}

export type Facts = RasterFacts | VectorFacts;

/**
 * A code such as `EPSG:3035` as it is. A system without one comes as its whole definition, as WKT or PROJJSON, which
 * may be cut short.
 */
export function systemName(crs: string): string {
    if (crs.startsWith('{')) {
        return /"name"\s*:\s*"([^"]+)"/.exec(crs)?.[1] ?? 'Unnamed';
    }

    return /^[A-Z_0-9]+\["([^"]+)"/.exec(crs)?.[1] ?? crs;
}
