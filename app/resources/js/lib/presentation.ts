import { msg } from '@/lib/i18n';

export type PresentationKind = 'map' | 'story' | 'dashboard';

/** Pages translate them with `t`. */
export const kindNames: Record<PresentationKind, string> = {
    map: msg('Map'),
    story: msg('Story'),
    dashboard: msg('Dashboard'),
};

/** A dataset in a draft, as its author is told about it before publishing. */
export interface Used {
    /** What the author called the layers and charts from it. */
    titles: string[];
    /** Nothing if the author may not open it any more. */
    dataset: { id: string; title: string; number: number } | null;
    /** Withdrawn or not released. */
    is_held_back: boolean;
}

/** Why readers do not get this part. */
export function whyMissing({ dataset, is_held_back }: Used): string {
    if (!dataset) {
        return msg('You cannot open this dataset any more, or it is gone.');
    }

    return is_held_back
        ? msg('This version is withdrawn or not released yet.')
        : msg('Not everyone who can open the project can open this dataset.');
}
