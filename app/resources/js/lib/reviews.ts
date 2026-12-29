import { day } from './day';
import { t } from './i18n';

/** What the owner wants to give to everyone. */
export type Asks =
    | { kind: 'release'; number: number }
    | {
          kind: 'open';
          is_public: boolean;
          public_from: string | null;
          on_request: boolean;
          /** What people have to accept who ask for access. */
          terms: string | null;
          /** The project that it is in, or goes to, is not public. */
          waits_for_project: boolean;
      };

/** What the owner has sent for a review, and what became of it. */
export interface Review {
    id: string;
    /** Nothing once the group is deleted. */
    group: string | null;
    asks: Asks;
    note: string | null;
    created_at: string;
    /** Nothing while it waits. */
    approved: boolean | null;
    answer: string | null;
    /** Nothing once this person has closed their account. */
    decided_by: string | null;
    decided_at: string | null;
}

/** What happens once someone approves. */
export function asked(asks: Asks): string[] {
    if (asks.kind === 'release') {
        return [t('Release version :number to everyone.', { number: asks.number })];
    }

    return [
        asks.is_public && t('Make it public. Everyone can then see and download it.'),
        asks.public_from && t('Make it public on :date.', { date: day(asks.public_from) }),
        asks.on_request && t('Let everyone find it and ask for access. That gives nobody the files or the map.'),
        asks.waits_for_project && t('This takes effect only while its project is public, which it is not now.'),
    ].filter((line) => typeof line === 'string');
}

/** Whether everyone gets files, and not only the details of the dataset. */
export function opensFiles(asks: Asks): boolean {
    return asks.kind === 'release' || asks.is_public || asks.public_from !== null;
}

/** Who decided and when. */
export function decided({ approved, decided_by: name, decided_at }: Review): string {
    const date = day(decided_at ?? '');
    if (name) {
        return approved
            ? t('Approved by :name on :date.', { name, date })
            : t('Refused by :name on :date.', { name, date });
    }

    return approved ? t('Approved on :date.', { date }) : t('Refused on :date.', { date });
}
