import { Input, Select } from '@fluxui-dev/react';
import { useState } from 'react';

import { msg, t } from '@/lib/i18n';

/** Common open licences. The CC ones are written as a Zenodo import writes them, so that the same one reads the same. */
const COMMON: Record<string, string> = {
    'CC0 1.0': msg('Anyone may use the data for anything, without naming you.'),
    'CC BY 4.0': msg('Anyone may use, share and change the data, also to earn money, if they name you.'),
    'CC BY-SA 4.0': msg(
        'Anyone may use, share and change the data if they name you. What they share of it keeps this licence.',
    ),
    'CC BY-NC 4.0': msg('Anyone may use, share and change the data if they name you, but not to earn money.'),
    'ODbL 1.0': msg(
        'For databases. Anyone may use and change them if they name you. Changed ones they make public keep it.',
    ),
};

const OTHER = 'other';

/** The licence of a dataset: a common one with what it allows, or any other in the owner's words. */
export default function LicenceField({ defaultValue = '' }: { defaultValue?: string }) {
    const [choice, setChoice] = useState(
        defaultValue === '' || Object.hasOwn(COMMON, defaultValue) ? defaultValue : OTHER,
    );
    // Kept here, so that looking at another choice does not lose what was typed.
    const [typed, setTyped] = useState(Object.hasOwn(COMMON, defaultValue) ? '' : defaultValue);
    const other = choice === OTHER;

    return (
        <div className="flex flex-col gap-6">
            <Select
                // Only the field that holds the licence has its name, so that one value is sent.
                name={other ? undefined : 'licence'}
                label={t('Licence')}
                description={
                    Object.hasOwn(COMMON, choice) ? t(COMMON[choice]) : t('Under which terms others may use the data.')
                }
                placeholder={t('Choose a licence')}
                value={choice}
                onValueChange={setChoice}
                required
            >
                {Object.keys(COMMON).map((licence) => (
                    <Select.Option key={licence} value={licence}>
                        {licence}
                    </Select.Option>
                ))}
                <Select.Option value={OTHER}>{t('Another licence')}</Select.Option>
            </Select>
            {other && (
                <Input
                    name="licence"
                    label={t('Name of the licence')}
                    description={t('Or the terms in a few words.')}
                    value={typed}
                    onChange={(event) => setTyped(event.target.value)}
                    maxLength={255}
                    required
                />
            )}
        </div>
    );
}
