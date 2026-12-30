// The pictures of the user guide, with sample data. Run it on a system that was started empty
// (`docker compose down --volumes`, then `up`), because the accounts and datasets have fixed names.
import { expect, test, type Browser, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

import { account, root } from './accounts.ts';
import { archiveOf } from './photos.ts';

const pictures = `${root}docs/guide/images/`;
const PHONE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true };
const DESKTOP = { viewport: { width: 1280, height: 800 } };

/** An account with a name and address that read well in a picture. */
async function register(browser: Browser, first: string) {
    const made = await account(browser, `${first} Example`, `${first.toLowerCase()}@example.org`);
    await made.page.setViewportSize(DESKTOP.viewport);
    return made;
}

const inside = (service: string, ...command: string[]) =>
    execFileSync('docker', ['compose', 'exec', '-T', service, ...command], { cwd: root });
const app = (...command: string[]) => inside('app', 'geotrove', ...command);

/** Waits until the page and its map have stopped loading, and takes what fills the window. */
async function shot(page: Page, name: string) {
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(1500);
    const phone = page.viewportSize()!.width < 600;
    await page.screenshot({
        path: `${pictures}${name}${phone ? '-phone' : ''}.jpg`,
        type: 'jpeg',
        quality: phone ? 70 : 80,
        scale: phone ? 'device' : 'css',
        animations: 'disabled',
    });
}

/** A phone of the same person. */
async function phoneOf(browser: Browser, page: Page) {
    return (await browser.newContext({ ...PHONE, storageState: await page.context().storageState() })).newPage();
}

async function create(page: Page, title: string, description: string) {
    await page.goto('/datasets/create');
    await page.getByLabel('Title').fill(title);
    await page.getByLabel('Description').fill(description);
    await page.getByLabel('Licence').selectOption('CC BY 4.0');
    await page.getByRole('button', { name: 'Create dataset' }).click();
    await expect(page.getByRole('heading', { name: title })).toBeVisible();
}

async function upload(page: Page, file: string) {
    await page.getByLabel('Upload a GeoTIFF, NetCDF, GeoPackage,').setInputFiles(`${root}tests/data/${file}`);
    await page.getByRole('button', { name: 'Upload', exact: true }).click();
    await expect(page.getByRole('link', { name: 'Download', exact: true })).toBeVisible({ timeout: 5 * 60_000 });
    return new URL(page.url()).pathname;
}

async function makePublic(page: Page, dataset: string) {
    await page.goto(`${dataset}/project`);
    await page.getByRole('radio', { name: 'Everyone' }).click();
    await page.getByRole('checkbox', { name: /everyone may see and download it/ }).click();
    await page.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByRole('status')).toHaveText('Saved.');
}

async function publish(page: Page, project: string) {
    await page.getByRole('link', { name: 'Publish' }).click();
    await page.getByLabel('Project').selectOption(project);
    await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Published.' })).toBeVisible();
}

test('the pictures of the user guide', async ({ browser }) => {
    const { page } = await register(browser, 'Alex');
    const colleague = await register(browser, 'Sam');
    const admin = await register(browser, 'Robin');
    app('accounts:admin', admin.email);
    app('settings:set', 'help_contact', 'gis-help@example.org');
    const phone = await phoneOf(browser, page);
    const sets: Record<string, string> = {};

    await test.step('datasets', async () => {
        await page.goto('/datasets/create');
        await shot(page, 'new-dataset');
        for (const [key, title, description, file] of [
            ['height', 'Terrain height around Krems', 'Height above sea level, from the Copernicus DEM.', 'elevation-float32.tif'],
            ['land', 'Land cover around Krems', 'Forest, fields, water and built-up land in 2021, from ESA WorldCover.', 'landcover-classes-uint8.tif'],
            ['satellite', 'Satellite image around Krems', 'Sentinel-2 in true colour, 29 June 2023.', 'satellite-rgb-uint8.tif'],
            ['stations', 'Weather stations in Austria', 'Where weather is measured, from the NOAA station list.', 'weather-stations.csv'],
            ['sea', 'Sea surface temperature', 'The temperature of the sea on 1 January 2020, from NOAA.', 'sea-surface-temperature.nc'],
            ['europe', 'Europe: countries and cities', 'Countries and larger cities, from Natural Earth.', 'europe.gpkg'],
        ] as const) {
            await create(page, title, description);
            sets[key] = await upload(page, file);
        }
        await shot(page, 'dataset');
        await phone.goto(sets.europe!);
        await shot(phone, 'dataset');
        await page.goto(sets.height!);
        await shot(page, 'dataset-raster');
        await page.getByRole('link', { name: 'Edit map style' }).click();
        await expect(page.getByRole('button', { name: 'Save as default view' })).toBeVisible();
        await shot(page, 'style');
        await page.goto(sets.europe!);
        await page.getByRole('link', { name: 'Look at the table' }).click();
        await shot(page, 'table');
        await page.goto(sets.sea!);
        await shot(page, 'netcdf');

        // The stations again, with their places under names that are not recognised: such a file becomes a table.
        await create(page, 'Weather station list', 'Names and heights of the Austrian weather stations, from NOAA.');
        const list = readFileSync(`${root}tests/data/weather-stations.csv`, 'utf8');
        const [header, ...rows] = list.split('\n');
        await page.getByLabel('Upload a GeoTIFF, NetCDF, GeoPackage,').setInputFiles({
            name: 'weather-station-list.csv',
            mimeType: 'text/csv',
            buffer: Buffer.from([header!.replace('LAT', 'north').replace('LON', 'east'), ...rows].join('\n')),
        });
        await page.getByRole('button', { name: 'Upload', exact: true }).click();
        await expect(page.getByRole('link', { name: 'Look at the table' })).toBeVisible({ timeout: 5 * 60_000 });
        await shot(page, 'table-dataset');
    });

    await test.step('sharing and publishing', async () => {
        await page.goto(sets.europe!);
        await page.getByRole('button', { name: 'Share with people' }).click();
        await page.getByLabel('Email address').fill(colleague.email);
        await page.getByRole('button', { name: 'Share', exact: true }).click();
        await expect(page.getByRole('button', { name: /Remove access for Sam/ })).toBeVisible();
        await page.getByRole('button', { name: /Remove access for Sam/ }).scrollIntoViewIfNeeded();
        await shot(page, 'share');
        await page.goto(`${sets.europe}/project`);
        // Chosen but not saved: the page then lists what everyone would see.
        await page.getByRole('radio', { name: 'Everyone' }).click();
        await page.getByRole('checkbox', { name: /everyone may see and download it/ }).scrollIntoViewIfNeeded();
        await shot(page, 'project-and-access');
        await colleague.page.goto(sets.europe!);
        await page.goto(`${sets.europe}/log`);
        await shot(page, 'access-log');
        await page.goto('/projects');
        await page.getByLabel('Name').fill('Open maps of Krems');
        await page.getByRole('button', { name: 'Create project' }).click();
        await expect(page.getByRole('heading', { name: 'Open maps of Krems', level: 1 })).toBeVisible();
        await page.getByText('Settings and members').click();
        await page.getByRole('radio', { name: 'Everyone' }).click();
        await page.getByRole('button', { name: 'Save access' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');
        for (const key of ['height', 'land', 'satellite', 'europe']) await makePublic(page, sets[key]!);
        await page.goto('/datasets');
        await shot(page, 'datasets');
    });

    await test.step('a map, a story and a dashboard', async () => {
        await page.goto(sets.height!);
        await page.getByRole('button', { name: 'Use in a map' }).click();
        await expect(page).toHaveURL(/\/edit$/);
        await page.getByRole('button', { name: 'Add a dataset' }).click();
        await page.getByLabel('Search for a dataset').fill('Land cover');
        await page.getByRole('button', { name: 'Add Land cover around Krems' }).first().click();
        await expect(page.getByText('All changes are saved.')).toBeVisible();
        await page.goto(page.url());
        // From the view of the map down to its datasets.
        await page.getByRole('button', { name: 'Open the map with this view' }).evaluate((found) => found.scrollIntoView());
        await shot(page, 'map-editor');
        await publish(page, 'Open maps of Krems');
        const map = page.url().replace(/\/publish.*$/, '');
        await page.goto(map);
        await shot(page, 'map');
        await phone.goto(map);
        await shot(phone, 'map');

        await page.goto('/presentations');
        await page.getByRole('radio', { name: 'Story' }).click();
        await page.getByLabel('Title', { exact: true }).fill('From the river to the hills');
        await page.getByRole('button', { name: 'Create draft' }).click();
        await page.getByRole('button', { name: 'Add a dataset' }).click();
        await page.getByRole('button', { name: 'Add Terrain height around Krems' }).click();
        for (const text of [
            '## The valley\nThe Danube leaves the narrow Wachau valley at Krems.',
            '## The hills\nNorth of the town the land rises.',
        ]) {
            await page.getByRole('button', { name: 'Add a section' }).click();
            await page.getByLabel('Text of the section').last().fill(text);
        }
        await expect(page.getByText('All changes are saved.')).toBeVisible();
        await page.goto(page.url());
        await page.getByRole('button', { name: 'Add a section' }).evaluate((found) => found.scrollIntoView({ block: 'center' }));
        await shot(page, 'story-editor');
        await publish(page, 'Open maps of Krems');
        await phone.goto(page.url().replace(/\/publish.*$/, ''));
        await shot(phone, 'story');

        await page.goto('/presentations');
        await page.getByRole('radio', { name: 'Dashboard' }).click();
        await page.getByLabel('Title', { exact: true }).fill('Europe in numbers');
        await page.getByRole('button', { name: 'Create draft' }).click();
        await expect(page).toHaveURL(/\/edit$/);
        await page.getByRole('button', { name: 'Add a number or chart' }).click();
        await page.getByRole('button', { name: 'Add Europe: countries and cities' }).click();
        await page.getByLabel('Layer', { exact: true }).selectOption('places');
        await page.getByRole('button', { name: 'Add a map' }).click();
        await page.getByRole('button', { name: 'Add a dataset' }).click();
        await page.getByRole('button', { name: 'Add Europe: countries and cities' }).click();
        await expect(page.getByText('All changes are saved.')).toBeVisible();
        await page.goto(page.url());
        await shot(page, 'dashboard-editor');
        await publish(page, 'Open maps of Krems');
        await page.goto(page.url().replace(/\/publish.*$/, ''));
        await shot(page, 'dashboard');
        await page.goto('/presentations');
        await shot(page, 'presentations');
    });

    await test.step('what everyone sees', async () => {
        const guest = await (await browser.newContext(DESKTOP)).newPage();
        await guest.goto('/');
        await shot(guest, 'start');
        await guest.goto('/catalog');
        await shot(guest, 'catalog');
        const visitor = await (await browser.newContext(PHONE)).newPage();
        await visitor.goto('/catalog');
        await shot(visitor, 'catalog');
        await guest.goto('/projects');
        await shot(guest, 'sign-in');
    });

    await test.step('photos', async () => {
        const names = ['flooded-road', 'speed-sign', 'level-crossing', 'brick-wall', 'garden-gnomes', 'statue-face'];
        const archive = archiveOf(
            names.map((name) => `${root}tests/data/images/${name}.jpg`),
            names.map((_, index) => [15.595 + index * 0.004, 48.408 + (index % 3) * 0.002]),
        );
        await page.goto('/datasets/create');
        await page.getByRole('radio', { name: 'Photos' }).click();
        await page.getByLabel('Title').fill('A walk through town');
        await page.getByLabel('Licence').selectOption('CC-BY-2.0');
        await page.getByRole('checkbox', { name: /I may upload these photos/ }).click();
        await page.getByRole('button', { name: 'Create dataset' }).click();
        await expect(page.getByRole('heading', { name: 'A walk through town' })).toBeVisible();
        const collection = new URL(page.url()).pathname;
        await page.locator('input[type="file"]').setInputFiles(archive.path);
        await page.getByRole('button', { name: 'Upload', exact: true }).click();
        await expect(page.getByRole('link', { name: 'Check the photos' })).toBeVisible({ timeout: 20 * 60_000 });
        archive.remove();
        await page.goto(collection);
        await shot(page, 'photos');
        await page.getByRole('link', { name: 'Check the photos' }).click();
        await expect(page.getByRole('heading', { name: 'Check the photos' })).toBeVisible();
        await shot(page, 'check-photos');
    });

    await test.step('account, tokens, help and administration', async () => {
        await page.goto('/account');
        await shot(page, 'account');
        await page.goto('/tokens');
        await shot(page, 'tokens');
        await page.goto('/help');
        await shot(page, 'help');
        // The scheduler has not had its first turn yet, and the page would warn of that.
        app('health:check');
        await admin.page.goto('/admin');
        await shot(admin.page, 'admin');
        await admin.page.goto('/admin/settings');
        await shot(admin.page, 'admin-settings');
    });
});
