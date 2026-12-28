/** What a person decides about the photos of a collection, one after the other. */

import { csrfToken } from '@/lib/csrf';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';
import type { Doubt } from '@/lib/photos';
import type { Edges } from '@/lib/places';

export type Show = 'open' | 'checked' | 'withheld';

/** Where a photo is. One that waits is in no list until it is covered. */
export type Group = Show | 'waiting';

export interface CheckedPhoto {
    id: string;
    name: string;
    taken_at: string | null;
    state: 'waiting' | 'cleaned' | 'checked';
    withheld: boolean;
    run: string;
    unsure: { edges: Edges; reason: Doubt }[];
}

/** Places are to be covered too. */
export type Decision = 'check' | 'withhold' | 'show again' | Edges[];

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
    }
}

export function groupOf(photo: CheckedPhoto): Group {
    if (photo.state === 'waiting') return 'waiting';
    if (photo.withheld) return 'withheld';

    return photo.state === 'checked' ? 'checked' : 'open';
}

/** The numbers of the server, with what has been decided since it gave them. */
export function countsNow(
    counts: Record<Group, number>,
    before: CheckedPhoto[],
    now: CheckedPhoto[],
): Record<Group, number> {
    const result = { ...counts };
    before.forEach((photo, index) => {
        result[groupOf(photo)] -= 1;
        result[groupOf(now[index]!)] += 1;
    });

    return result;
}

function requestOf(run: string, decision: Decision): [action: string, init: RequestInit] {
    if (typeof decision !== 'string')
        return ['areas', { method: 'POST', body: JSON.stringify({ run, areas: decision }) }];
    if (decision === 'check') return ['check', { method: 'POST', body: JSON.stringify({ run }) }];

    return ['withhold', { method: decision === 'withhold' ? 'POST' : 'DELETE' }];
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
        response = await fetch(`/images/${photo.id}/${action}`, { ...init, headers, keepalive: true });
    } catch {
        throw new NotStored('The connection was lost.');
    }
    if (response.ok) return;
    switch (response.status) {
        case 403:
            throw new NotStored(`${NEEDS_TWO_STEP}. Load this page again to set it up.`);
        case 404:
            throw new NotStored('This photo is gone, or you have been signed out.');
        case 413:
        case 422:
            throw new NotStored('The server did not take these places. Mark fewer, or withhold the photo.');
        case 409:
            throw new NotStored('This photo has changed since you opened the page. Load the photos again.');
        default:
            throw new NotStored('The server could not store it. Try again in a moment.');
    }
}
