/** What the server says about the contents of a file. */
export interface RasterFacts {
    /** A code such as `EPSG:3035`, or else what the system is called. */
    crs_name: string;
    width: number;
    height: number;
    /** Across and down, in the units of the coordinate system. */
    pixel_size: [number, number];
    bands: number;
}

export interface VectorFacts {
    layer_count: number;
    layers: {
        name: string;
        geometry: 'point' | 'line' | 'polygon' | 'mixed';
        crs_name: string;
        rows: number;
        column_count: number;
        columns: { name: string; type: string }[];
    }[];
}

export type Facts = RasterFacts | VectorFacts;
