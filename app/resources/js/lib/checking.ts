/** What a person decides about the photos of a collection, one after the other. */

import { csrfToken } from '@/lib/csrf';
import { t } from '@/lib/i18n';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';
import type { Doubt } from '@/lib/photos';
import type { Edges } from '@/lib/places';

export type Show = 'open' | 'checked' | 'withheld';

/** Where a photo is. One that waits is in no list until it is covered, and one that is deleted is in none any more. */
export type Group = Show | 'waiting' | 'deleted';

/** How many there are. Nobody counts those that are deleted. */
export type Counts = Record<Exclude<Group, 'deleted'>, number>;

export interface CheckedPhoto {
    id: string;
    name: string;
    taken_at: string | null;
    state: 'waiting' | 'cleaned' | 'checked' | 'deleted';
    withheld: boolean;
    /** Hidden until someone decides about a report. */
    reported: boolean;
    run: string;
    unsure: { edges: Edges; reason: Doubt }[];
}

/** Places are to be covered too. */
export type Decision = 'check' | 'withhold' | 'show again' | 'delete' | Edges[];

/** The photo once the decision is stored. */
export function after(photo: CheckedPhoto, decision: Decision): CheckedPhoto {
    if (typeof decision !== 'string') return { ...photo, state: 'waiting' };
    switch (decision) {
        case 'check':
            return { ...photo, state: 'checked' };
        case 'withhold':
            return { ...photo, withheld: true };
        case 'show again':
            return { ...photo, withheld: false };
        case 'delete':
            return { ...photo, state: 'deleted' };
    }
}

export function groupOf(photo: CheckedPhoto): Group {
    if (photo.state === 'waiting' || photo.state === 'deleted') return photo.state;
    if (photo.withheld) return 'withheld';

    return photo.state === 'checked' ? 'checked' : 'open';
}

/** The numbers of the server, with what has been decided since it gave them. */
export function countsNow(counts: Counts, before: CheckedPhoto[], now: CheckedPhoto[]): Counts {
    const result = { ...counts, deleted: 0 };
    before.forEach((photo, index) => {
        result[groupOf(photo)] -= 1;
        result[groupOf(now[index]!)] += 1;
    });

    const { deleted: _, ...left } = result;

    return left;
}

function requestOf(run: string, decision: Decision): [action: string, init: RequestInit] {
    if (typeof decision !== 'string')
        return ['/areas', { method: 'POST', body: JSON.stringify({ run, areas: decision }) }];
    if (decision === 'check') return ['/check', { method: 'POST', body: JSON.stringify({ run }) }];

    if (decision === 'delete') return ['', { method: 'DELETE' }];

    return ['/withhold', { method: decision === 'withhold' ? 'POST' : 'DELETE' }];
}

export class NotStored extends Error {}

/** Stores a decision. Rejects with `NotStored` and what to tell the person. */
export async function decide(photo: { id: string; run: string }, decision: Decision): Promise<void> {
    const headers: Record<string, string> = { accept: 'application/json', 'x-xsrf-token': csrfToken() };
    const [action, init] = requestOf(photo.run, decision);
    if (init.body) headers['content-type'] = 'application/json';

    let response: Response;
    try {
        // It goes on when the person leaves the page right after the last photo.
        response = await fetch(`/images/${photo.id}${action}`, { ...init, headers, keepalive: true });
    } catch {
        throw new NotStored(t('The connection was lost.'));
    }
    if (response.ok) return;
    switch (response.status) {
        case 403:
            throw new NotStored(`${t(NEEDS_TWO_STEP)}. ${t('Load this page again to set it up.')}`);
        case 404:
            throw new NotStored(t('This photo is gone, or you have been signed out.'));
        case 413:
        case 422:
            throw new NotStored(t('The server did not take these places. Mark fewer, or withhold the photo.'));
        case 409:
            throw new NotStored(t('This photo has changed since you opened the page. Load the photos again.'));
        default:
            throw new NotStored(t('The server could not store it. Try again in a moment.'));
    }
}
