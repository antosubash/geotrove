/** Sizes as `readable_size` of the server counts them: 1 GB is a thousand million bytes. */
export const UNITS = { MB: 1e6, GB: 1e9, TB: 1e12 } as const;

export type Unit = keyof typeof UNITS;

/** A stored number of bytes as it is typed: in the largest unit that it fills, so that nothing is rounded away. */
export function inUnit(bytes: string | null): { number: string; unit: Unit } {
    if (bytes === null) {
        return { number: '', unit: 'GB' };
    }
    const size = Number(bytes);
    const unit = size >= UNITS.TB ? 'TB' : size >= UNITS.GB ? 'GB' : 'MB';

    return { number: String(size / UNITS[unit]), unit };
}

/** What the server stores. Text that is no number goes as it is, and the server says what is wrong with it. */
export function toBytes(number: string, unit: Unit): string {
    const typed = number.trim();
    // Digits with one decimal mark. A comma before three digits could also part thousands.
    const isPlain = /^\d+([.,]\d+)?$/.test(typed) && !/^[1-9]\d{0,2},\d{3}$/.test(typed);

    return isPlain ? String(Math.round(Number(typed.replace(',', '.')) * UNITS[unit])) : number;
}
