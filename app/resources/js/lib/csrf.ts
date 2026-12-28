/** The token that the server wants with each request that changes something. `fetch` does not send it by itself. */
export function csrfToken(): string {
    const cookie = document.cookie.split('; ').find((cookie) => cookie.startsWith('XSRF-TOKEN='));

    return decodeURIComponent(cookie?.slice('XSRF-TOKEN='.length) ?? '');
}
