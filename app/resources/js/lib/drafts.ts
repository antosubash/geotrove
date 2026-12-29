/** Drafts of the title, the description and the keywords of a dataset by a language model. */

import { askAi } from '@/lib/ask-ai';
import { t } from '@/lib/i18n';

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
    const draft = await askAi<{ title: string; description: string; keywords: string[] }>(
        `/datasets/${datasetId}/details/draft`,
        {},
        signal,
        {
            gone: t('You can no longer ask for a draft here. Load this page again.'),
            failed: t('The server could not write a draft. Try again in a moment.'),
        },
    );
    return { title: draft.title, description: draft.description, keywords: draft.keywords.join('\n') };
}
