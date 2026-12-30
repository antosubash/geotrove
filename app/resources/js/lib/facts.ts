/** What the server says about the contents of a file. */
export interface RasterFacts {
    /** A code such as `EPSG:3035`, or else what the system is called. */
    crs_name: string;
    width: number;
    height: number;
    /** Across and down, in the units of the coordinate system. */
    pixel_size: [number, number];
    bands: number;
    /** Only for a NetCDF file. */
    variable_count?: number;
    variables?: { name: string; title: string; unit: string | null; level: string | null; times: (string | null)[] }[];
}

export interface VectorFacts {
    layer_count: number;
    layers: {
        name: string;
        geometry: 'point' | 'line' | 'polygon' | 'mixed';
        crs_name: string;
        rows: number;
        /** The columns of longitude and latitude that the points of a table are made from. */
        coordinates: [string, string] | null;
        column_count: number;
        columns: { name: string; type: string }[];
    }[];
}

/** Rows without places. */
export interface TableFacts {
    layer_count: number;
    layers: Pick<VectorFacts['layers'][number], 'name' | 'rows' | 'column_count' | 'columns'>[];
}

export type Facts = RasterFacts | VectorFacts | TableFacts;
