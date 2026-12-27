const COLOURS = ['#2563eb', '#db2777', '#d97706', '#059669', '#7c3aed', '#dc2626'];

/** The colour of a layer of a vector file, on the map and in its legend. */
export function layerColour(index: number): string {
    return COLOURS[index % COLOURS.length]!;
}
