import { Select } from '@fluxui-dev/react';
import { router } from '@inertiajs/react';

import { currentLanguage, t } from '@/lib/i18n';

/** Each language is named in itself, so that its readers find it. */
export const LANGUAGES = { en: 'English', de: 'Deutsch' };

export default function LanguageSwitch({ className = '' }: { className?: string }) {
    return (
        <Select
            aria-label={t('Language')}
            value={currentLanguage()}
            onValueChange={(language) => router.put('/language', { language: String(language) })}
            className={className}
        >
            {Object.entries(LANGUAGES).map(([code, name]) => (
                <Select.Option key={code} value={code}>
                    {name}
                </Select.Option>
            ))}
        </Select>
    );
}
