import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vite-plus/test';

import Markdown from './Markdown';

const drawn = (text: string) => renderToStaticMarkup(<Markdown text={text} />);

describe('Markdown', () => {
    it('draws headings, bold, italics, lists and links', () => {
        const html = drawn('# Rain\n\n**Much** and *little*\n\n- one\n\n1. two\n\n[more](https://example.org)');

        for (const part of ['<h2', '<strong>Much</strong>', '<em>little</em>', '<ul', '<ol']) {
            expect(html).toContain(part);
        }
        expect(html).toContain('href="https://example.org"');
        expect(drawn('[write](mailto:a@example.org)')).toContain('href="mailto:a@example.org"');
    });

    it('does nothing with HTML, scripts, pictures and other links', () => {
        const html = drawn(
            '<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\nHello <b onclick="x()">you</b> ' +
                '![picture](https://example.org/a.png)\n\n[a](javascript:alert(1)) [b](data:text/html,x) [c](/logout) [d](https:/logout)',
        );

        for (const part of ['<script', '<img', 'onclick', 'onerror', 'href', 'javascript:', 'example.org']) {
            expect(html).not.toContain(part);
        }
        // The words of a link that leads nowhere stay.
        expect(html).toContain('Hello ');
        expect(html).toContain('a b c');
    });

    it('keeps the words of what it does not draw', () => {
        expect(drawn('> said `once`')).toContain('said once');
    });

    it('draws what is nested too deeply as it was written, instead of failing', () => {
        for (const text of [
            `${'>'.repeat(9990)}a`,
            `${'- '.repeat(4990)}a`,
            `${'1. '.repeat(3000)}a`,
            `${'*'.repeat(4999)}a${'*'.repeat(4999)}`,
            `${'> - '.repeat(2000)}a`,
            `${'-    '.repeat(900)}a`,
            `${'1.    '.repeat(900)}a`,
            `${'>\t'.repeat(1999)}a`,
            // JavaScript ends a line at these two, and Markdown does not.
            `${'- '.repeat(900)}-\u2028a`,
            `${'- '.repeat(900)}-\u2029a`,
            `${'-    '.repeat(900)}-\u2028a`,
            `\uFEFF${'- '.repeat(900)}a`,
            `a\r${'- '.repeat(900)}a`,
            Array.from({ length: 30 }, (_, line) => `${' '.repeat(line * 2)}- a`).join('\n'),
        ]) {
            expect(drawn(text)).toContain('whitespace-pre-wrap');
        }
    });

    it('takes a line that separates for what it is', () => {
        expect(drawn(`**a**\n\n${'-'.repeat(60)}\n\n${'* '.repeat(40)}\n\nb`)).toContain('<strong>');
    });

    it('draws an ordinary text with many hyphens and numbers', () => {
        const line = 'A well-known north-east study of 2020-2021, e.g. 3.5 to 4.5 - or more. '.repeat(100);

        expect(drawn(`**a** ${line}`)).toContain('<strong>');
        // A rule of stars or dashes nests nothing, however long.
        expect(drawn(`**a**\n\n${'* '.repeat(30)}\n\n${'-'.repeat(200)}`)).toContain('<strong>');
    });

    it('keeps a signature line from turning a text raw', () => {
        expect(drawn(`**a**\n\n${'_'.repeat(40)}`)).toContain('<strong>');
    });
});
