import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vite-plus/test';

import { isInApp } from './anchor';
import Button from './Button';
import { ErrorText } from './field';
import Link from './Link';
import Switch from './Switch';
import Table from './Table';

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

    it('name a switch by the name it is given, not by the words beside it', () => {
        const html = renderToStaticMarkup(<Switch aria-label="Sign-up" label="On" checked />);

        expect(html).toContain('aria-label="Sign-up"');
        expect(html).not.toContain('aria-labelledby');
    });

    it('put a table in a box that can scroll, and align its cells', () => {
        const html = renderToStaticMarkup(
            <Table containerClassName="mt-6">
                <Table.Columns>
                    <Table.Column align="end">Total</Table.Column>
                </Table.Columns>
                <Table.Rows>
                    <Table.Row>
                        <Table.Cell align="end">1</Table.Cell>
                    </Table.Row>
                </Table.Rows>
            </Table>,
        );

        expect(html).toMatch(/^<div class="[^"]*overflow-x-auto[^"]*mt-6"><table/);
        expect(html).toMatch(/<th scope="col" class="[^"]*text-end/);
        expect(html).toMatch(/<td class="[^"]*text-end/);
    });

    it('keep a button that is busy where the keyboard is', () => {
        const html = renderToStaticMarkup(<Button loading>Save</Button>);

        expect(html).toContain('aria-disabled="true"');
        expect(html).not.toContain(' disabled=""');
    });

    it('tie the refusal of a switch to it', () => {
        const html = renderToStaticMarkup(<Switch label="Sign-up" error="No" />);

        expect(html).toContain('aria-invalid="true"');
        expect(html).toMatch(/aria-describedby="([^"]+)-error"[\s\S]*id="\1-error"/);
    });
});
