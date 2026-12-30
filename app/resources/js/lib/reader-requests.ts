/** How what a reader sees asks the server for tiles, values, numbers and photos. */

let prefix = '';
let always: RequestInit = {};

/**
 * For a frame on another website: its addresses are under `/embed`, and no cookie goes with a question, so that
 * someone who is signed in gets what a guest gets.
 */
export function requestAsGuest(): void {
    prefix = '/embed';
    always = { credentials: 'omit' };
}

/** Whether the page is in a frame on another website. A link there opens a new tab, as few pages may be framed. */
export function isFramed(): boolean {
    return prefix !== '';
}

export function readerRequest(path: string, init: RequestInit): Promise<Response> {
    return fetch(prefix + path, { ...init, ...always });
}

/** A copy of a photo. A frame asks the addresses that have no session. */
export function photoAddress(imageId: string, size: string): string {
    return `${isFramed() ? '/public' : ''}/images/${imageId}/${size}`;
}
