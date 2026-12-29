/** A request that a language model answers, and what to tell the person if it does not. */

import { csrfToken } from '@/lib/csrf';
import { t } from '@/lib/i18n';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';

/** Posts and reads the answer. Rejects with what to tell the person: `gone` for a 404, `failed` for the rest. */
export async function askAi<Answer>(
    url: string,
    body: object,
    signal: AbortSignal,
    { gone, failed }: { gone: string; failed: string },
): Promise<Answer> {
    let response: Response;
    let answer: Answer & { message?: string };
    try {
        response = await fetch(url, {
            method: 'POST',
            headers: { accept: 'application/json', 'content-type': 'application/json', 'x-xsrf-token': csrfToken() },
            body: JSON.stringify(body),
            signal,
        });
        answer = await response.json();
    } catch {
        throw new Error(t('The connection was lost.'));
    }
    if (response.ok) {
        return answer;
    }
    switch (response.status) {
        case 403:
            throw new Error(`${t(NEEDS_TWO_STEP)}. ${t('Load this page again to set it up.')}`);
        case 404:
            throw new Error(gone);
        case 422:
            throw new Error(answer.message);
        default:
            throw new Error(failed);
    }
}
