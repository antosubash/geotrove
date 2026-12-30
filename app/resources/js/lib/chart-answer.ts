import { csrfToken } from '@/lib/csrf';
import type { Answer, ChartPart } from '@/lib/chart';
import { t } from '@/lib/i18n';
import { readerRequest } from '@/lib/reader-requests';

/** `two-step` if the reader first has to set up two-step sign-in, or else what to tell them. */
export type Asked = { answer: Answer } | { failure: string };

/** Seconds before each new try while the server is busy. */
const WAITS = [2, 5, 10, 20];

/**
 * The numbers of a chart: of what is published, which the server keeps, or without `readAt` from the file, for
 * its author. `choice` is the value that a reader chose on a dashboard. A busy server is asked again for a reader, but not for an author, whose questions are counted.
 */
export async function answerTo(
    chart: ChartPart,
    readAt: string | undefined,
    signal: AbortSignal,
    choice?: string | null,
): Promise<Asked> {
    const query = choice == null ? '' : `?choice=${encodeURIComponent(choice)}`;
    const ask = () =>
        readAt
            ? readerRequest(`${readAt}/charts/${chart.id}${query}`, {
                  headers: { Accept: 'application/json' },
                  signal,
              })
            : fetch(`/versions/${chart.version_id}/summary`, {
                  method: 'POST',
                  headers: {
                      Accept: 'application/json',
                      'Content-Type': 'application/json',
                      'X-XSRF-TOKEN': csrfToken(),
                  },
                  body: JSON.stringify(chart.question),
                  signal,
              });

    try {
        let response = await ask();
        for (const seconds of readAt ? WAITS : []) {
            if (response.status !== 429) break;
            // Not all charts of a page at the same moment.
            await pause(seconds * (1 + Math.random() / 2), signal);
            response = await ask();
        }
        if (response.ok) return { answer: (await response.json()) as Answer };
        if (response.status === 403) return { failure: 'two-step' };
        if (response.status === 422 || response.status === 429) {
            const { message } = (await response.json()) as { message?: string };
            if (message) return { failure: message };
        }
    } catch {
        // The same as an answer that says nothing.
    }

    return { failure: t('This chart cannot be loaded now. Try again later.') };
}

function pause(seconds: number, signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
        const timer = setTimeout(resolve, seconds * 1000);
        signal.addEventListener('abort', () => {
            clearTimeout(timer);
            reject(new DOMException('', 'AbortError'));
        });
    });
}
