// People with an account of their own.
import { expect, type Browser } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const root = fileURLToPath(new URL('../..', import.meta.url));
// A new set of accounts each time, so that the tests can run again on the same system. Registration
// allows six a minute, and a run takes five.
const run = Date.now();
const password = 'a long password for this test';

/** Registers in a browser of its own. The address is confirmed in the database, as no mail is sent. */
export async function account(browser: Browser, name: string) {
    const page = await (await browser.newContext()).newPage();
    const email = `${name}-${run}@example.com`;
    await page.goto('/register');
    await page.getByLabel('Name').fill(name);
    await page.getByLabel('Email address').fill(email);
    await page.getByLabel('Password', { exact: true }).fill(password);
    await page.getByLabel('Confirm password', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Create account' }).click();
    await expect(page).not.toHaveURL(/\/register/);

    const update = `update users set email_verified_at = now() where email = '${email}'`;
    execFileSync('docker', ['compose', 'exec', '-T', 'db', 'psql', '-U', 'geotrove', '-c', update], { cwd: root });

    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    page.on('console', (message) => {
        if (message.type() === 'error') errors.push(message.text());
    });
    return { page, email, errors };
}
