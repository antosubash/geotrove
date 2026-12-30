import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vite-plus/test';

import { isInApp } from './anchor';
import Button from './Button';
import { ErrorText } from './field';
import Link from './Link';

describe('the components', () => {
    it('give the address to an element that they are drawn as', () => {
        expect(renderToStaticMarkup(<Button href="/a" render={<a />} />)).toContain('href="/a"');
        expect(renderToStaticMarkup(<Link href="/b" render={<a />} />)).toContain('href="/b"');
        expect(renderToStaticMarkup(<Link render={<a href="/c" />} />)).toContain('href="/c"');
    });

    it('hide the words of a button that is being sent, and keep its name', () => {
        const html = renderToStaticMarkup(<Button loading>Save</Button>);

        expect(html).toContain('<span class="inline-flex items-center gap-2 opacity-0">Save</span>');
        expect(html).toContain('disabled');
    });

    it('say a refusal to a screen reader', () => {
        expect(renderToStaticMarkup(<ErrorText>Wrong</ErrorText>)).toContain('role="alert"');
    });

    it('know which addresses are pages of this app', () => {
        const here = 'https://geotrove.example.org';

        expect(isInApp('/datasets', here)).toBe(true);
        expect(isInApp('?page=2', here)).toBe(true);
        expect(isInApp(`${here}/projects?page=2`, here)).toBe(true);
        expect(isInApp('//other.example.org/a', here)).toBe(false);
        expect(isInApp('https://other.example.org/a', here)).toBe(false);
        expect(isInApp('mailto:a@example.org', here)).toBe(false);
        expect(isInApp('#part', here)).toBe(false);
    });
});
