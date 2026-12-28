/**
 * The texts of the pages in the reader's language. English is written in the code and is the key, as on the server, so
 * `lang/` serves both. `:name` is replaced by the value of that name.
 */
import { Fragment, type ReactNode } from 'react';

export type Entry = string | Partial<Record<Intl.LDMLPluralRule | '=0', string>>;
export type Table = Record<string, Entry>;

let language = 'en';
let table: Table = {};

export function useTable(of: string, texts: Table) {
    language = of;
    table = texts;
}

/** Reads the texts of a language before the first page is drawn. */
export async function loadLanguage(of: string) {
    let texts: Table = {};
    if (of === 'de') {
        try {
            texts = (await import('../../../lang/de.json')).default as Table;
        } catch {
            // Without its texts a page reads in English, which is better than no page.
        }
    }
    useTable(of, texts);
}

export function currentLanguage() {
    return language;
}

/** For `toLocaleString` and its like. English readers keep the formats of their browser. */
export function formats() {
    return language === 'en' ? undefined : language;
}

type Values = Record<string, string | number>;

export function t(text: string, values?: Values): string {
    const found = table[text];

    return filled(typeof found === 'string' && found !== '' ? found : text, values);
}

/** A text that depends on a number, which replaces `:count`. The key is the English plural. */
export function tc(count: number, one: string, other: string, values?: Values): string {
    const found = table[other];
    let form = count === 1 ? one : other;
    if (typeof found === 'object') {
        const rule = new Intl.PluralRules(language).select(count);
        form = (count === 0 ? found['=0'] : undefined) || found[rule] || found.other || form;
    }

    return filled(form, { count: count.toLocaleString(formats()), ...values });
}

/** A text with elements in it, such as a link. The translation can put them in another order. */
export function rich(text: string, values: Record<string, ReactNode>): ReactNode {
    return t(text)
        .split(/(:\w+)/)
        .map((part, place) => {
            const name = part.slice(1);

            // The parts keep their places, so the place is a good key.
            // eslint-disable-next-line react/no-array-index-key
            return <Fragment key={place}>{part.startsWith(':') && name in values ? values[name] : part}</Fragment>;
        });
}

/** Marks a text that `t` gets later, such as one in a list, so that the check finds it. */
export function msg<Text extends string>(text: Text): Text {
    return text;
}

function filled(text: string, values?: Values) {
    return text.replace(/:(\w+)/g, (whole, name: string) => String(values?.[name] ?? whole));
}
