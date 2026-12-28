/** Sends a file to the server in parts. An upload that stopped continues when `uploadFile` is called again. */

import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';

const PARTS_AT_ONCE = 3;
const RETRY_AFTER_SECONDS = [1, 2, 4, 8, 16];

export interface UploadLimit {
    max_bytes: number;
    /** The same as people read it, such as "1 GB". */
    max_size: string;
}

/**
 * Why an upload stopped:
 * - `refused`: the server does not take this file
 * - `interrupted`: the connection or the server failed; the upload can be continued
 * - `signed-out`: the session has ended; the upload can be continued after signing in
 * - `two-step`: this person must first set up two-step sign-in; the upload can be continued after that
 * - `ended`: the upload no longer exists
 */
export type StopReason = 'refused' | 'interrupted' | 'signed-out' | 'two-step' | 'ended';

export class UploadStopped extends Error {
    constructor(
        readonly reason: StopReason,
        message: string,
    ) {
        super(message);
    }
}

interface StoredPart {
    number: number;
    size: number;
}

/** Announces a file as the next version of a dataset. */
export async function startUpload(
    datasetId: string,
    file: File,
    limit: UploadLimit,
    /** What has changed since the last version, which the server asks for once there is one. */
    changeNote?: string,
): Promise<{ versionId: string; partSize: number }> {
    if (file.size > limit.max_bytes) {
        throw new UploadStopped('refused', `Files can be at most ${limit.max_size}`);
    }

    // Not repeated by itself: if only the answer was lost, that would start a second upload.
    const response = await send(`/datasets/${datasetId}/versions`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ name: file.name, size: file.size, change_note: changeNote }),
    });
    const { version_id, part_size } = await jsonOf<{ version_id: string; part_size: number }>(response);

    return { versionId: version_id, partSize: part_size };
}

/** Sends the parts that have not arrived yet and completes the upload. Rejects with `UploadStopped`. */
export async function uploadFile(
    file: File,
    versionId: string,
    partSize: number,
    { onProgress, signal }: { onProgress?: (sentBytes: number) => void; signal?: AbortSignal } = {},
): Promise<void> {
    const url = `/versions/${versionId}`;
    const count = Math.ceil(file.size / partSize);
    const sizeOf = (number: number) => Math.min(partSize, file.size - (number - 1) * partSize);

    const parts = await withRetries(async () => jsonOf<StoredPart[]>(await send(`${url}/parts`, { signal })), signal);
    const stored = new Map(parts.map((part) => [part.number, part.size]));
    const missing = Array.from({ length: count }, (_, index) => index + 1).filter(
        (number) => stored.get(number) !== sizeOf(number),
    );

    let sentBytes = file.size - missing.reduce((sum, number) => sum + sizeOf(number), 0);
    onProgress?.(sentBytes);

    // When one part fails for good, the others stop too.
    const failed = new AbortController();
    const stop = signal ? AbortSignal.any([signal, failed.signal]) : failed.signal;
    const sendParts = async () => {
        for (let number = missing.shift(); number !== undefined; number = missing.shift()) {
            const part = `${url}/parts/${number}`;
            const start = (number - 1) * partSize;
            const body = file.slice(start, start + partSize);
            await withRetries(() => send(part, { method: 'PUT', body, signal: stop }), stop);
            sentBytes += sizeOf(number);
            onProgress?.(sentBytes);
        }
    };
    try {
        await Promise.all(Array.from({ length: PARTS_AT_ONCE }, sendParts));
    } catch (error) {
        failed.abort();
        // Another tab may have finished the same upload. Completing it tells, and may be repeated.
        if (!(error instanceof UploadStopped && error.reason === 'ended')) {
            throw error;
        }
    }

    // The request itself is not cut off. The server could then still be joining the parts while the upload is removed,
    // and the file would stay behind with nothing that refers to it.
    await withRetries(() => send(`${url}/complete`, { method: 'POST' }), signal);
}

/** Removes an unfinished upload with everything that has arrived. Rejects with `UploadStopped`. */
export async function giveUpUpload(versionId: string): Promise<void> {
    await send(`/versions/${versionId}/upload`, { method: 'DELETE' });
}

async function withRetries<T>(attempt: () => Promise<T>, signal?: AbortSignal): Promise<T> {
    for (const seconds of RETRY_AFTER_SECONDS) {
        try {
            return await attempt();
        } catch (error) {
            if (signal?.aborted || !(error instanceof UploadStopped) || error.reason !== 'interrupted') {
                throw error;
            }
        }
        await new Promise((resolve) => setTimeout(resolve, seconds * 1000));
        signal?.throwIfAborted();
    }

    return attempt();
}

async function send(url: string, init: RequestInit): Promise<Response> {
    const headers = new Headers(init.headers);
    headers.set('accept', 'application/json');
    // `fetch` does not send the token by itself, and it changes when the person signs in again.
    headers.set('x-xsrf-token', csrfToken());

    const response = await fetchOrStop(url, { ...init, headers });
    if (response.ok) {
        return response;
    }

    // A guest gets the same 404 as for a dataset that does not exist, or a 403 for an old token.
    if (response.status === 403 || response.status === 404) {
        await stopIfKeptOut();
    }
    switch (response.status) {
        case 404:
            throw new UploadStopped('ended', 'This upload no longer exists.');
        case 409:
            throw new UploadStopped('ended', await messageOf(response));
        case 413:
        case 422:
            throw new UploadStopped('refused', await messageOf(response));
        default:
            throw new UploadStopped('interrupted', 'The server could not take the file.');
    }
}

function csrfToken(): string {
    const cookie = document.cookie.split('; ').find((cookie) => cookie.startsWith('XSRF-TOKEN='));

    return decodeURIComponent(cookie?.slice('XSRF-TOKEN='.length) ?? '');
}

/** Everyone who can go on may open the list of datasets, so its answer tells why someone cannot. */
async function stopIfKeptOut(): Promise<void> {
    const { status } = await fetchOrStop('/datasets', { headers: { accept: 'application/json' } });
    if (status === 401) {
        throw new UploadStopped('signed-out', 'Your session has ended.');
    }
    if (status === 403) {
        throw new UploadStopped('two-step', NEEDS_TWO_STEP);
    }
}

async function fetchOrStop(url: string, init: RequestInit): Promise<Response> {
    try {
        return await fetch(url, init);
    } catch {
        throw new UploadStopped('interrupted', 'The connection was lost.');
    }
}

/** The connection can still break while the answer arrives. */
async function jsonOf<T>(response: Response): Promise<T> {
    try {
        return (await response.json()) as T;
    } catch {
        throw new UploadStopped('interrupted', 'The connection was lost.');
    }
}

async function messageOf(response: Response): Promise<string> {
    const fallback = 'The server refused the file.';
    try {
        const answer = (await response.json()) as { message?: string; errors?: Record<string, string[]> };

        return Object.values(answer.errors ?? {})[0]?.[0] ?? answer.message ?? fallback;
    } catch {
        return fallback;
    }
}
