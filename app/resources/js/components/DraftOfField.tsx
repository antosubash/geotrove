import { Button, Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';

interface Props {
    /** What the field is called. */
    field: string;
    /** Nothing once it is accepted or rejected. */
    draft: string | undefined;
    onAccept: (draft: string) => void;
    onReject: () => void;
}

/** A draft for one field, below that field. Shown as plain text, whatever it holds. */
export default function DraftOfField({ field, draft, onAccept, onReject }: Props) {
    if (draft === undefined) return null;

    return (
        <section
            aria-label={t('Draft for :field', { field })}
            className="-mt-3 flex flex-col gap-3 rounded-lg bg-zinc-50 p-3 dark:bg-zinc-700/50"
        >
            <Text size="sm">{t('Draft by AI')}</Text>
            <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                {draft}
            </Text>
            <div className="flex flex-wrap gap-2">
                <Button
                    size="sm"
                    aria-label={t('Accept the draft for :field', { field })}
                    onClick={() => onAccept(draft)}
                >
                    {t('Accept')}
                </Button>
                <Button
                    size="sm"
                    variant="ghost"
                    aria-label={t('Reject the draft for :field', { field })}
                    onClick={onReject}
                >
                    {t('Reject')}
                </Button>
            </div>
        </section>
    );
}
