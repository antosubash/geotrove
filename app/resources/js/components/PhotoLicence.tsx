import { Select } from '@fluxui-dev/react';

import { msg, t } from '@/lib/i18n';

/** The two choices that are words. The stored value stays English. */
const WORDS: string[] = [msg('All rights reserved'), msg('Unknown or not the same for all photos')];

/** The licence of a collection of photos. The server says what can be chosen. */
export default function PhotoLicence({ choices, defaultValue }: { choices: string[]; defaultValue?: string }) {
    return (
        <Select
            name="licence"
            label={t('Licence')}
            description={t(
                'It holds for every photo in the collection. Once the collection is public, everyone sees the checked photos, unless all rights are reserved or the licence is unknown.',
            )}
            placeholder={t('Choose a licence')}
            defaultValue={defaultValue}
            required
        >
            {choices.map((licence) => (
                <Select.Option key={licence} value={licence}>
                    {WORDS.includes(licence) ? t(licence) : licence}
                </Select.Option>
            ))}
        </Select>
    );
}
