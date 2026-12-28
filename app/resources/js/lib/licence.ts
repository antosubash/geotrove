/** The licences that are words. The stored value stays English, what a person reads is translated. */

import { msg, t } from '@/lib/i18n';

const WORDS: string[] = [
    msg('All rights reserved'),
    msg('Unknown or not the same for all photos'),
    msg('Not given on Zenodo'),
];

export function licenceName(licence: string) {
    return WORDS.includes(licence) ? t(licence) : licence;
}
