import { Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';

/** The terms that someone has accepted, folded because they can be long. */
export default function Terms({ text }: { text: string }) {
    return (
        <details>
            <summary className="cursor-pointer text-sm text-zinc-500 dark:text-zinc-300">
                {t('Terms that were accepted')}
            </summary>
            <Text className="mt-2 whitespace-pre-line wrap-anywhere">{text}</Text>
        </details>
    );
}
