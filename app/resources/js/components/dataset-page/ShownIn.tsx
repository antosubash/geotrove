import { Heading } from '@fluxui-dev/react';

import PresentationCards from '@/components/PresentationCards';
import { t } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';

/** The maps, stories and dashboards in which this person finds the dataset. */
export default function ShownIn({ presentations }: { presentations: PresentationEntry[] }) {
    if (presentations.length === 0) return null;

    return (
        <section className="flex flex-col gap-3" aria-labelledby="shown-in">
            <Heading size="lg" level={2} id="shown-in">
                {t('Shown in')}
            </Heading>
            <PresentationCards presentations={presentations} />
        </section>
    );
}
