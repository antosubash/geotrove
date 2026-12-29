/** Drafts of the title, the description and the keywords of a dataset by a language model. */

import { csrfToken } from '@/lib/csrf';
import { t } from '@/lib/i18n';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';

/** What the page says before anyone asks for a draft. */
export interface Offer {
    /** Who gets what is sent. */
    to: string;
    is_in_house: boolean;
    /** False if the provider is outside and may not learn about this dataset. */
    is_allowed: boolean;
}

/** As the fields of the form hold them, with one keyword per line. */
export interface Texts {
    title: string;
    description: string;
    keywords: string;
}

/** Asks for a draft. Rejects with what to tell the person. */
export async function askForDraft(datasetId: string, signal: AbortSignal): Promise<Texts> {
    let response: Response;
    let answer: { title: string; description: string; keywords: string[]; message?: string };
    try {
        response = await fetch(`/datasets/${datasetId}/details/draft`, {
            method: 'POST',
            headers: { accept: 'application/json', 'x-xsrf-token': csrfToken() },
            signal,
        });
        answer = await response.json();
    } catch {
        throw new Error(t('The connection was lost.'));
    }
    if (response.ok) {
        return { title: answer.title, description: answer.description, keywords: answer.keywords.join('\n') };
    }
    switch (response.status) {
        case 403:
            throw new Error(`${t(NEEDS_TWO_STEP)}. ${t('Load this page again to set it up.')}`);
        case 404:
            throw new Error(t('You can no longer ask for a draft here. Load this page again.'));
        case 422:
            throw new Error(answer.message);
        default:
            throw new Error(t('The server could not write a draft. Try again in a moment.'));
    }
}
