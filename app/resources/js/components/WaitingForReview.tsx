import { Callout, Link as TextLink } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';

/** What the reader has sent for a review to be published here. Only its author is given any. */
export default function WaitingForReview({ presentations }: { presentations: PresentationEntry[] }) {
    if (presentations.length === 0) return null;

    return (
        <Callout heading={t('Waiting for a review')}>
            <ul className="flex flex-col gap-1">
                {presentations.map(({ id, title }) => (
                    <li key={id} className="wrap-anywhere">
                        <TextLink href={`/presentations/${id}/edit`}>{title}</TextLink>
                    </li>
                ))}
            </ul>
        </Callout>
    );
}
