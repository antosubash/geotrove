/** Questions about the catalog in plain words, which a language model turns into the catalog's filters. */

import { csrfToken } from '@/lib/csrf';
import { t } from '@/lib/i18n';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';

/** Who gets the question. */
export interface Asked {
    to: string;
    is_in_house: boolean;
}

export interface Found {
    /** By the names of the fields of the catalog's address. Only those that are set. */
    filters: Record<string, string>;
    /** Filters of the answer that did not fit. */
    left_out: string[];
}

/** Asks for the filters of a question. Rejects with what to tell the person. */
export async function askCatalog(question: string, signal: AbortSignal): Promise<Found> {
    let response: Response;
    let answer: Found & { message?: string };
    try {
        response = await fetch('/catalog/question', {
            method: 'POST',
            headers: { accept: 'application/json', 'content-type': 'application/json', 'x-xsrf-token': csrfToken() },
            body: JSON.stringify({ question }),
            signal,
        });
        answer = await response.json();
    } catch {
        throw new Error(t('The connection was lost.'));
    }
    if (response.ok) {
        return { filters: answer.filters, left_out: answer.left_out };
    }
    switch (response.status) {
        case 403:
            throw new Error(`${t(NEEDS_TWO_STEP)}. ${t('Load this page again to set it up.')}`);
        case 404:
            throw new Error(t('You can no longer ask a question here. Load this page again.'));
        case 422:
            throw new Error(answer.message);
        default:
            throw new Error(t('The server could not answer the question. Try again in a moment.'));
    }
}
