// A year of monthly maps, which no file in tests/data has, written in the classic NetCDF format.
const [CHAR, FLOAT, DOUBLE] = [2, 5, 6] as const;
const [DIMENSIONS, VARIABLES, ATTRIBUTES] = [10, 11, 12] as const;

const int = (value: number) => {
    const bytes = Buffer.alloc(4);
    bytes.writeInt32BE(value);
    return bytes;
};
const padded = (bytes: Buffer) => Buffer.concat([bytes, Buffer.alloc((4 - (bytes.length % 4)) % 4)]);
const name = (text: string) => Buffer.concat([int(text.length), padded(Buffer.from(text))]);
const list = (tag: number, entries: Buffer[]) => Buffer.concat([int(tag), int(entries.length), ...entries]);

interface Variable {
    name: string;
    dimensions: number[];
    attributes: Record<string, string>;
    type: typeof FLOAT | typeof DOUBLE;
    values: number[];
}

function variable(name: string, dimensions: number[], units: string, values: number[], type: Variable['type']) {
    return { name, dimensions, attributes: { units }, type, values };
}

function data({ type, values }: Variable): Buffer {
    const size = type === FLOAT ? 4 : 8;
    const bytes = Buffer.alloc(values.length * size);
    values.forEach((value, index) =>
        type === FLOAT ? bytes.writeFloatBE(value, index * size) : bytes.writeDoubleBE(value, index * size),
    );
    return bytes;
}

/** Sea temperature and ice cover, each for the twelve months of 1980. */
export function monthly(): Buffer {
    const months = Array.from({ length: 12 }, (_, month) => month);
    const lat = Array.from({ length: 18 }, (_, row) => -85 + row * 10);
    const lon = Array.from({ length: 36 }, (_, column) => -175 + column * 10);
    const grid = (offset: number) =>
        months.flatMap((month) => lat.flatMap((y) => lon.map((x) => offset + month + (x + y) / 100)));
    const variables: Variable[] = [
        variable('time', [0], 'days since 1980-01-01', months.map((month) => 15 + month * 30), DOUBLE),
        variable('lat', [1], 'degrees_north', lat, DOUBLE),
        variable('lon', [2], 'degrees_east', lon, DOUBLE),
        variable('sst', [0, 1, 2], 'Celsius', grid(10), FLOAT),
        variable('ice', [0, 1, 2], '%', grid(40), FLOAT),
    ];
    // Where the data of a variable begins is part of the header, whose length does not depend on it.
    const header = (begins: number[]) =>
        Buffer.concat([
            Buffer.from('CDF\x01'),
            int(0),
            list(DIMENSIONS, [
                Buffer.concat([name('time'), int(months.length)]),
                Buffer.concat([name('lat'), int(lat.length)]),
                Buffer.concat([name('lon'), int(lon.length)]),
            ]),
            int(0),
            int(0),
            list(
                VARIABLES,
                variables.map((entry, index) =>
                    Buffer.concat([
                        name(entry.name),
                        int(entry.dimensions.length),
                        ...entry.dimensions.map(int),
                        list(
                            ATTRIBUTES,
                            Object.entries(entry.attributes).map(([key, text]) =>
                                Buffer.concat([name(key), int(CHAR), name(text)]),
                            ),
                        ),
                        int(entry.type),
                        int(data(entry).length),
                        int(begins[index]!),
                    ]),
                ),
            ),
        ]);
    let begin = header(variables.map(() => 0)).length;
    const begins = variables.map((entry) => {
        const at = begin;
        begin += data(entry).length;
        return at;
    });

    return Buffer.concat([header(begins), ...variables.map(data)]);
}
