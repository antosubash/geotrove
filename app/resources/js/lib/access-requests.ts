import { day } from './day';
import { msg, t } from './i18n';

export type View = 'waiting' | 'answered' | 'sent';

/** What became of a request that someone has sent. */
export type State = 'waiting' | 'granted' | 'refused' | 'ended';

export const views: Record<View, string> = {
    waiting: msg('Waiting for you'),
    answered: msg('Answered'),
    sent: msg('Sent by you'),
};

export const states: Record<State, string> = {
    waiting: msg('The owner has not answered yet.'),
    granted: msg('The owner has granted it.'),
    refused: msg('The owner has refused it.'),
    ended: msg('It ended without an answer. The data is not offered any more, or you got access in another way.'),
};

/** Where someone who can only find a dataset stands with it. */
export type Asking = { terms: string | null } & (
    | { state: 'guest' | 'login' | 'open' | 'unreachable' }
    | { state: 'waiting'; id: string; created_at: string }
    | { state: 'refused'; decided_at: string; answer: string | null; again_from: string }
);

/** The day of the answer and what it was. */
export function answered(state: State, at: string | null): string {
    return at ? t(':date: :what', { date: day(at), what: t(states[state]) }) : t(states[state]);
}
