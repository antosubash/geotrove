import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';

import { isInApp } from './anchor';
import Button from './Button';
import Callout from './Callout';
import Checkbox from './Checkbox';
import CheckboxGroup from './CheckboxGroup';
import Dropdown from './Dropdown';
import { ErrorText } from './field';
import Input from './Input';
import Link from './Link';
import Radio from './Radio';
import Select from './Select';
import Switch from './Switch';
import Table from './Table';
import Text from './Text';

// Fields ask the page what the server refused, and there is no page here.
vi.mock('@inertiajs/react', async (original) => ({
    ...(await original<typeof import('@inertiajs/react')>()),
    usePage: () => ({ props: { errors: {} } }),
}));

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

    it('put what a callout holds below its heading', () => {
        const html = renderToStaticMarkup(
            <Callout heading="Waiting">
                <Text>Soon.</Text>
            </Callout>,
        );

        expect(html).toMatch(/Waiting<\/div>.*Soon\./);
    });

    it('offer to choose where nothing is chosen yet', () => {
        const html = renderToStaticMarkup(
            <Select label="Column" placeholder="Choose a column" value="" onValueChange={() => {}}>
                <Select.Option value="x">x</Select.Option>
            </Select>,
        );

        expect(html).toMatch(/<option value="" disabled="" hidden="" selected="">Choose a column<\/option>/);
    });

    it('say why a box has to be ticked', () => {
        const html = renderToStaticMarkup(<Checkbox label="I accept" error="Accept them" />);

        expect(html).toContain('role="alert"');
        expect(html).toContain('aria-invalid="true"');
    });

    it('draw choices beside each other as one control', () => {
        const html = renderToStaticMarkup(
            <Radio.Group variant="segmented" aria-label="Which" value="a">
                <Radio value="a" label="All" />
            </Radio.Group>,
        );

        expect(html).toContain('role="radiogroup"');
        expect(html).toContain('All');
        expect(html).not.toContain('<label');
    });

    it('keep a box the same one when a refusal appears beside it', () => {
        const without = renderToStaticMarkup(<Checkbox label="I accept" />);
        const refused = renderToStaticMarkup(<Checkbox label="I accept" error="Accept them" />);

        expect(without).toMatch(/^<div[^>]*><div[^>]*><span/);
        expect(refused).toMatch(/^<div[^>]*><div[^>]*><span/);
    });

    it('say beside the label that a field may stay empty', () => {
        const html = renderToStaticMarkup(<Input label="Title" badge="Optional" />);

        expect(html).toMatch(/<label[^>]*>Title<span[^>]*>Optional<\/span><\/label>/);
    });

    it('tie the words about a box, a list and a set of choices to each', () => {
        const box = renderToStaticMarkup(<Checkbox label="I may" description="I took them." />);
        const list = renderToStaticMarkup(<Select label="Licence" description="Terms for others." />);
        const group = renderToStaticMarkup(<Radio.Group label="File" description="The rest is attached." />);

        for (const html of [box, group]) {
            const id = html.match(/<p id="([^"]+)"/)?.[1];
            expect(id).toBeDefined();
            expect(html).toMatch(new RegExp(`aria-describedby="[^"]*${id}`));
        }
        expect(list).toContain('Terms for others.');
    });

    it('name a card of a choice by its label, and describe it', () => {
        const html = renderToStaticMarkup(
            <Radio.Group variant="cards" aria-label="Kind" value="a">
                <Radio value="a" label="Photos" description="A zip" />
            </Radio.Group>,
        );

        const card = html.match(/<span[^>]*role="radio"[^>]*>/)?.[0] ?? '';
        expect(card).toContain('aria-labelledby');
        expect(card).toContain('aria-describedby');
        expect(html).toMatch(/role="radio"[^>]*>.*Photos.*<\/span>/s);
        expect(html).not.toContain('<label');
    });

    it('choose nothing by itself where it offers to choose', () => {
        const html = renderToStaticMarkup(
            <Select name="licence" placeholder="Choose a licence">
                <Select.Option value="x">x</Select.Option>
            </Select>,
        );

        expect(html).toMatch(/<option value="" disabled="" hidden="" selected="">/);
    });

    it('say that a button opens a menu', () => {
        const html = renderToStaticMarkup(
            <Dropdown>
                <Dropdown.Trigger>
                    <Button>Type</Button>
                </Dropdown.Trigger>
                <Dropdown.Menu>
                    <Dropdown.RadioGroup value="" onValueChange={() => {}}>
                        <Dropdown.Radio value="">Any</Dropdown.Radio>
                    </Dropdown.RadioGroup>
                </Dropdown.Menu>
            </Dropdown>,
        );

        expect(html).toContain('aria-haspopup="menu"');
        expect(html).toContain('aria-expanded="false"');
    });

    it('draw words within a line as part of it', () => {
        expect(renderToStaticMarkup(<Text inline>a</Text>)).toMatch(/^<span /);
    });

    it('keep words normal inside a heavier label, unless asked otherwise', () => {
        expect(renderToStaticMarkup(<Text>a</Text>)).toContain('font-normal');
        expect(renderToStaticMarkup(<Text className="font-medium">a</Text>)).not.toContain('font-normal');
    });

    it('tick the boxes of a group that its value names', () => {
        const html = renderToStaticMarkup(
            <CheckboxGroup label="Show" value={['name']}>
                <Checkbox value="name" label="name" />
                <Checkbox value="code" label="code" />
            </CheckboxGroup>,
        );

        expect(
            html
                .match(
                    /role="checkbox"[^>]*aria-checked="(true|false)"|aria-checked="(true|false)"[^>]*role="checkbox"/g,
                )
                ?.map((box) => box.includes('"true"')),
        ).toEqual([true, false]);
        expect(html).toContain('role="group"');
    });

    it('refuse a choice that cannot be made', () => {
        const html = renderToStaticMarkup(
            <Radio.Group variant="segmented" aria-label="Which" value="a">
                <Radio value="b" label="Bars" disabled />
            </Radio.Group>,
        );

        expect(html).toContain('aria-disabled="true"');
    });

    it('tell a screen reader what a callout is for', () => {
        expect(renderToStaticMarkup(<Callout role="alert">Wrong</Callout>)).toContain('role="alert"');
    });

    it('draw a button with nothing but an icon as a square around a larger icon', () => {
        const Icon = ({ className }: { className?: string }) => <svg className={className} />;

        const alone = renderToStaticMarkup(<Button size="sm" icon={Icon} aria-label="Up" />);
        expect(alone).toContain('w-8');
        expect(alone).toContain('px-0');
        expect(alone).toContain('<svg class="size-5 shrink-0"');

        const worded = renderToStaticMarkup(
            <Button size="sm" icon={Icon}>
                Up
            </Button>,
        );
        expect(worded).toContain('px-3');
        expect(worded).toContain('<svg class="size-4 shrink-0"');
    });

    it('draw a callout as words alone, on white unless it warns', () => {
        const plain = renderToStaticMarkup(<Callout heading="Note" text="More" />);

        expect(plain).not.toContain('<svg');
        expect(plain).toContain('bg-white');
        expect(renderToStaticMarkup(<Callout variant="warning">Wait</Callout>)).toContain('border-yellow-400');
    });

    it('write on a callout dark enough to be read', () => {
        for (const variant of ['success', 'warning'] as const) {
            const html = renderToStaticMarkup(<Callout variant={variant} heading="Head" text="Body" />);

            expect(html).not.toMatch(/(^|[ "])text-(green|yellow)-[1-6]00/);
        }
    });
});
