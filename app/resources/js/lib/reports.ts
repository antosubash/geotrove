import { msg, t } from '@/lib/i18n';

/** What someone can say about a photo that they see. */
export type Reason = 'private' | 'offensive' | 'rights' | 'mistake';

export const reasonNames: Record<Reason, string> = {
    private: msg('A face, a number plate or something else that is private'),
    offensive: msg('Offensive or dangerous content'),
    rights: msg('Copyright or a wrong credit'),
    mistake: msg('A wrong place, a wrong date or another mistake'),
};

export const reasons = Object.keys(reasonNames) as Reason[];

/** What the form for a report needs to know. */
export interface ReportForm {
    /** Without a confirmed account, nobody finds the outcome on a page. */
    as_guest: boolean;
    /** Whether they can leave an address to get it by email. */
    asks_email: boolean;
    /** Whom else to ask, in the institute's words. */
    contact: string | null;
}

/** What those who check a collection made of a report. */
export type Decided = 'keep' | 'withhold' | 'corrected' | 'deleted';

const outcomes: Record<Decided, string> = {
    keep: msg('Someone has looked at the photo and found nothing wrong.'),
    withhold: msg('The photo was hidden from others.'),
    corrected: msg('It was corrected.'),
    deleted: msg('The photo was deleted.'),
};

/** What to tell the person who sent it. */
export function outcomeOf(decision: Decided | null, hides: boolean): string {
    if (decision) return t(outcomes[decision]);

    return hides ? t('Nobody has decided yet. Others do not see the photo until then.') : t('Nobody has decided yet.');
}
