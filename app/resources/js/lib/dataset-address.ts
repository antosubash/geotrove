const ID = '[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}';

/** The id in the address of a dataset, also of one of its pages, or an id alone. */
export function datasetId(address: string): string | null {
    const text = address.trim().toLowerCase();

    return (
        new RegExp(`/datasets/(${ID})(?![0-9a-f-])`).exec(text)?.[1] ?? new RegExp(`^${ID}$`).exec(text)?.[0] ?? null
    );
}
