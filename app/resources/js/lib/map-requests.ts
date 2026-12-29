/** How a map asks the server for tiles and values. */

let prefix = '';
let always: RequestInit = {};

/**
 * For the map on another website: its addresses are under `/embed`, and no cookie goes with a question, so that
 * someone who is signed in gets what a guest gets.
 */
export function requestAsGuest(): void {
    prefix = '/embed';
    always = { credentials: 'omit' };
}

export function mapRequest(path: string, init: RequestInit): Promise<Response> {
    return fetch(prefix + path, { ...init, ...always });
}
