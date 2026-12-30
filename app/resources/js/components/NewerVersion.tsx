/** The offer of a newer version of a layer's dataset, with what the layer would lose by it, or why there is none. */

import { Button, Text } from '@/components/ui';

import { t } from '@/lib/i18n';
import type { Newer, Offer } from '@/lib/map-draft';

type NewerVersionProps = {
    offer: Newer;
    /** What the list calls the layer. */
    name: string;
    /** The offer does not fit the layer yet. */
    stale: boolean;
    onTake: (offer: Offer) => void;
};

export default function NewerVersion({ offer, name, stale, onTake }: NewerVersionProps) {
    if ('no_map' in offer) {
        return (
            <Text>
                {t(
                    'The newest version of this dataset (version :number) is a table without places, so it has no map. This layer stays on its present version.',
                    { number: offer.no_map },
                )}
            </Text>
        );
    }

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
                onClick={() => onTake(offer)}
            >
                {t('Use version :number', { number })}
            </Button>
        </div>
    );
}
