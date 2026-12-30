import { expect, test } from 'vite-plus/test';

import { hiding, parts } from './hidden';

test('ordinary text of any language stays as it is', () => {
    for (const text of ['Snow depth, 2024\nin “cm”', 'Schneehöhe', '积雪深度', 'עומק השלג', 'Ledů – 5 %', '🗺']) {
        expect(parts(text)).toEqual([{ text, isHidden: false }]);
    }
    expect(parts('')).toEqual([]);
});

test('characters that nobody would see are named', () => {
    expect(parts('Snow\u200B\u200Cdepth')).toEqual([
        { text: 'Snow', isHidden: false },
        { text: 'U+200B U+200C', isHidden: true },
        { text: 'depth', isHidden: false },
    ]);
    // Tags, a change of direction, a soft hyphen, a selector, a filler, a wide space, a tab, a private character.
    for (const hidden of [
        '\u{E0041}',
        '\u202E',
        '\u2066',
        '\u00AD',
        '\u{E0100}',
        '\u3164',
        '\u2800',
        '\u2003',
        '\t',
        '\uE000',
    ]) {
        expect(parts(`a${hidden}b`).map(({ isHidden }) => isHidden)).toEqual([false, true, false]);
    }
});

test('texts with hidden characters are found wherever they are', () => {
    const content = { title: 'Rain', view: null, sections: [{ text: 'a\u200Bb', shown: ['c'], opacity: 1 }] };

    expect(hiding(content)).toEqual(['a\u200Bb']);
});
