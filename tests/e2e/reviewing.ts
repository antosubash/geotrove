// A map that everyone gets only after someone has looked at it.
import { expect, type Browser, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';

import { accessible } from './accessible.ts';
import { root } from './accounts.ts';

const inside = (service: string, ...command: string[]) =>
    execFileSync('docker', ['compose', 'exec', '-T', service, ...command], { cwd: root });

/** The author sends a map of this public dataset, the reviewer sees it drawn and approves, and then a guest gets it. */
export async function reviewsAMap(
    browser: Browser,
    author: Page,
    reviewer: { page: Page; email: string },
    dataset: string,
) {
    const group = `Reviewers ${Date.now()}`;
    const members = `
        with made as (
            insert into groups (name, created_at, updated_at) values ('${group}', now(), now()) returning id
        )
        insert into group_members (group_id, user_id)
        select made.id, users.id from made, users where email = '${reviewer.email}'`;
    inside('db', 'psql', '-U', 'geotrove', '-v', 'ON_ERROR_STOP=1', '-c', members);
    inside('app', 'geotrove', 'settings:set', 'reviewers', group);
    try {
        const map = await sends(author, dataset);
        const guest = await (await browser.newContext()).newPage();
        expect((await guest.goto(map))?.status()).toBe(404);

        const { page } = reviewer;
        await page.setViewportSize({ width: 360, height: 740 });
        await page.goto('/reviews');
        const tile = page.waitForResponse(
            (response) => /\/versions\/[^/]+\/raster\/\d/.test(response.url()) && response.status() === 200,
        );
        await page.getByRole('link', { name: 'Read and decide' }).click();
        await expect(page.getByRole('heading', { name: 'Ice on the lakes', level: 1 })).toBeVisible();
        await tile;
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
        await accessible(page);
        await page.getByRole('checkbox', { name: 'I have looked at everything' }).click();
        await page.getByRole('button', { name: 'Approve' }).click();
        await expect(page.getByText('Approved. It is done as asked.')).toBeVisible();

        expect((await guest.goto(map))?.status()).toBe(200);
        await expect(guest.getByRole('heading', { name: 'Ice on the lakes', level: 1 })).toBeVisible();
    } finally {
        inside('app', 'geotrove', 'settings:reset', 'reviewers');
    }
}

/** Makes the map, sends it for a review from a public project, and returns the address of its page. */
async function sends(page: Page, dataset: string) {
    await page.setViewportSize({ width: 360, height: 740 });
    await page.goto('/projects');
    await page.getByLabel('Name').fill('Lakes');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('heading', { name: 'Lakes', level: 1 })).toBeVisible();
    await page.getByText('Settings and members').click();
    await page.getByRole('radio', { name: 'Everyone' }).click();
    await page.getByRole('button', { name: 'Save access' }).click();
    await expect(page.getByRole('status')).toHaveText('Saved.');

    await page.goto('/presentations');
    await page.getByLabel('Title', { exact: true }).fill('Ice on the lakes');
    await page.getByRole('button', { name: 'Create draft' }).click();
    await page.getByRole('button', { name: 'Add a dataset' }).click();
    await page.getByRole('button', { name: `Add ${dataset}` }).click();
    await expect(page.getByText('All changes are saved.')).toBeVisible();
    const draft = new URL(page.url()).pathname;

    await page.goto(draft.replace(/edit$/, 'publish'));
    await page.getByLabel('Project').selectOption('Lakes');
    await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
    await accessible(page);
    await page.getByRole('button', { name: 'Send for review' }).click();
    await expect(page.getByText('Waits for a review by')).toBeVisible();
    await accessible(page);
    return draft.replace(/\/edit$/, '');
}
