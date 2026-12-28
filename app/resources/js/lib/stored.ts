/** Words that the server stores in English, translated where a person reads them. */

import { msg, t } from '@/lib/i18n';

/** A line of the authors. The Zenodo import writes the last one of a list that is too long. */
export function authorName(line: string): string {
    const others = /^and (\d+) others$/.exec(line);

    return others ? t('and :count others', { count: others[1]! }) : line;
}

/** GDAL's names for what a column holds. */
const COLUMN_TYPES: string[] = [
    msg('Binary'),
    msg('Boolean'),
    msg('Date'),
    msg('DateTime'),
    msg('Float32'),
    msg('Int16'),
    msg('Integer'),
    msg('Integer64'),
    msg('Integer64List'),
    msg('IntegerList'),
    msg('JSON'),
    msg('Real'),
    msg('RealList'),
    msg('String'),
    msg('StringList'),
    msg('Time'),
    msg('UUID'),
];

export function columnType(name: string): string {
    return COLUMN_TYPES.includes(name) ? t(name) : name;
}
