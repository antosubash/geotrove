/** How much of the storage someone uses. All sizes are written as people read them, such as "1 GB". */
export interface Storage {
    used: string;
    /** Nothing if there is no limit. */
    limit: string | null;
    left: string | null;
}

export default function StorageUse({ storage: { used, limit, left } }: { storage: Storage }) {
    const use =
        limit === null
            ? `You use ${used} of storage.`
            : `You use ${used} of your ${limit} of storage, so ${left} is left.`;

    // Else the number looks wrong beside the files one can see.
    return `${use} Unfinished uploads and imports count too.`;
}
