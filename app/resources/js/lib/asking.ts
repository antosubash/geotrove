/** Questions about the catalog in plain words, which a language model turns into the catalog's filters. */

import { askAi } from '@/lib/ask-ai';
import { t } from '@/lib/i18n';

/** Who gets the question. */
export interface Provider {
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
export function askCatalog(question: string, signal: AbortSignal): Promise<Found> {
    return askAi<Found>('/catalog/question', { question }, signal, {
        gone: t('You can no longer ask a question here. Load this page again.'),
        failed: t('The server could not answer the question. Try again in a moment.'),
    });
}
