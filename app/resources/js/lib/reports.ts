import { msg } from '@/lib/i18n';

/** What someone can say about a photo that they see. */
export type Reason = 'private' | 'offensive' | 'rights' | 'mistake';

export const reasonNames: Record<Reason, string> = {
    private: msg('A face, a number plate or something else that is private'),
    offensive: msg('Offensive or dangerous content'),
    rights: msg('Copyright or a wrong credit'),
    mistake: msg('A wrong place, a wrong date or another mistake'),
};

export const reasons = Object.keys(reasonNames) as Reason[];
