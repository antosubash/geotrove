import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { askForDraft } from '@/lib/drafts';

const ask = () => askForDraft('1', new AbortController().signal);

function answer(status: number, body: unknown) {
    vi.stubGlobal(
        'fetch',
        vi.fn(async () => new Response(typeof body === 'string' ? body : JSON.stringify(body), { status })),
    );
}

beforeEach(() => vi.stubGlobal('document', { cookie: '' }));
afterEach(() => vi.unstubAllGlobals());

test('the keywords of a draft come one per line, as the form wants them', async () => {
    answer(200, { title: 'Snow', description: 'Deep.', keywords: ['snow', 'Alps'] });

    expect(await ask()).toEqual({ title: 'Snow', description: 'Deep.', keywords: 'snow\nAlps' });
});

test('a refusal says why', async () => {
    answer(422, { message: 'You have asked for many drafts lately.' });

    await expect(ask()).rejects.toThrow('You have asked for many drafts lately.');
});

test('an answer that is no JSON, and a lost connection, end with a message', async () => {
    answer(502, '<html>');
    await expect(ask()).rejects.toThrow('The connection was lost.');

    answer(500, { message: 'Server Error' });
    await expect(ask()).rejects.toThrow('The server could not write a draft. Try again in a moment.');
});
