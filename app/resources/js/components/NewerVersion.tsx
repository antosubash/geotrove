/** The offer of a newer version of a layer's dataset, with what the layer would lose by it. */

import { Button, Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';
import type { Offer } from '@/lib/map-draft';

type NewerVersionProps = {
    offer: Offer;
    /** What the list calls the layer. */
    name: string;
    /** The offer does not fit the layer yet. */
    stale: boolean;
    onTake: () => void;
};

export default function NewerVersion({ offer, name, stale, onTake }: NewerVersionProps) {
    const { number } = offer.source;

    return (
        <div className="flex flex-col items-start gap-2 rounded-md border border-zinc-200 p-3 dark:border-zinc-600">
            <Text>{t('There is a newer version of this dataset (version :number).', { number })}</Text>
            {offer.left_out.length > 0 && (
                <>
                    <Text>{t('With it, the map loses:')}</Text>
                    <ul className="list-disc pl-5">
                        {offer.left_out.map((note) => (
                            <li key={note}>
                                <Text>{note}</Text>
                            </li>
                        ))}
                    </ul>
                </>
            )}
            <Button
                size="sm"
                aria-label={t('Use version :number of :title', { number, title: name })}
                disabled={stale}
                onClick={onTake}
            >
                {t('Use version :number', { number })}
            </Button>
        </div>
    );
}
