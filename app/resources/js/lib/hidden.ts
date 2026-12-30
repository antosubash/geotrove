/**
 * Characters that a page does not show, or that change the direction of reading. They could hide something in a text
 * that looks harmless. A line break shows by itself. Other spaces than the usual one look the same, but are not.
 */
const HIDDEN = /[\p{C}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\u2800]|(?! )\p{Zs}/u;

export interface Part {
    text: string;
    /** The characters are hidden, and `text` names them. */
    isHidden: boolean;
}

/** Splits a text, and names the hidden characters in it. Several in a row are one part. */
export function parts(text: string): Part[] {
    const found: Part[] = [];
    for (const character of text) {
        const isHidden = character !== '\n' && HIDDEN.test(character);
        const last = found.at(-1);
        const shown = isHidden ? name(character) : character;
        if (last?.isHidden === isHidden) {
            last.text += isHidden ? ` ${shown}` : shown;
        } else {
            found.push({ text: shown, isHidden });
        }
    }

    return found;
}

/** All texts anywhere in this that hold such characters. */
export function hiding(value: unknown): string[] {
    if (typeof value === 'string') {
        return parts(value).some(({ isHidden }) => isHidden) ? [value] : [];
    }

    return value !== null && typeof value === 'object' ? Object.values(value).flatMap(hiding) : [];
}

function name(character: string): string {
    return `U+${character.codePointAt(0)?.toString(16).toUpperCase().padStart(4, '0')}`;
}
