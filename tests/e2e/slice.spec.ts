// The whole first slice in a browser: upload, convert, draw, share, and refuse everyone else.
import { expect, test, type Browser, type CDPSession, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

import { accessible } from './accessible.ts';
import { account, root } from './accounts.ts';
import { monthly } from './monthly.ts';
import { reviewsAMap } from './reviewing.ts';

const files = [
    { name: 'elevation-float32.tif', title: 'Elevation', tiles: /\/versions\/[^/]+\/raster\/\d/ },
    { name: 'europe.gpkg', title: 'Europe', tiles: /\/versions\/[^/]+\/vector\/\d/ },
];

/** Waits for a tile with something in it. Ask for it before the map can appear. */
function drawnTile(page: Page, tiles: RegExp) {
    return page.waitForResponse((response) => tiles.test(response.url()) && response.status() === 200, {
        timeout: 3 * 60_000,
    });
}

async function seeMap(page: Page, tile: ReturnType<typeof drawnTile>) {
    await expect(page.getByRole('region', { name: 'Map of the dataset' }).locator('canvas')).toBeVisible();
    return (await tile).url();
}

test('an owner and a colleague see both maps, and nobody else finds them', async ({ browser }) => {
    const owner = await account(browser, 'owner');
    const colleague = await account(browser, 'colleague');
    const stranger = await account(browser, 'stranger');
    const shared: { url: string; tile: string; tiles: RegExp }[] = [];

    for (const file of files) {
        await test.step(`the owner uploads ${file.name} and sees its map`, async () => {
            const { page } = owner;
            await page.goto('/datasets/create');
            await page.getByLabel('Title').fill(file.title);
            await page.getByLabel('Licence').selectOption('CC BY 4.0');
            await page.getByRole('button', { name: 'Create dataset' }).click();
            await expect(page.getByRole('heading', { name: file.title })).toBeVisible();

            const tile = drawnTile(page, file.tiles);
            await page.getByLabel('Upload a GeoTIFF, NetCDF, GeoPackage,').setInputFiles(`${root}tests/data/${file.name}`);
            // A cancelled upload leaves nothing behind, and the same file can go up at once.
            const part = '**/versions/*/parts/*';
            await page.route(part, () => {});
            await page.getByRole('button', { name: 'Upload', exact: true }).click();
            page.once('dialog', (dialog) => void dialog.accept());
            await page.getByRole('button', { name: 'Cancel upload' }).click();
            await expect(page.getByText('The upload was cancelled.')).toBeVisible();
            await page.unroute(part);
            await page.getByRole('button', { name: 'Upload', exact: true }).click();
            // The page asks again by itself until the file is converted.
            const drawn = await seeMap(page, tile);
            await expect(page.getByRole('link', { name: 'Download', exact: true })).toBeVisible();

            // Beside the map, each long part is a line that opens.
            await page.getByRole('button', { name: 'Share with people' }).click();
            await page.getByLabel('Email address').fill(colleague.email);
            await page.getByRole('button', { name: 'Share', exact: true }).click();
            await expect(page.getByRole('button', { name: 'Remove access for colleague' })).toBeVisible();
            // A screen reader hears that it was done.
            await expect(page.getByRole('status').filter({ hasText: /colleague/ })).toBeVisible();
            // The form is empty again, and what it shows is what it sends next.
            await page.getByRole('radio', { name: 'Editor' }).click();
            await page.getByLabel('Email address').fill(colleague.email);
            await page.getByRole('button', { name: 'Share', exact: true }).click();
            await expect(page.getByRole('radio', { name: 'Viewer' })).toBeChecked();
            await page.getByLabel('Email address').fill(colleague.email);
            await page.getByRole('button', { name: 'Share', exact: true }).click();
            await expect(page.getByLabel('Email address')).toHaveValue('');
            shared.push({ url: page.url(), tile: drawn, tiles: file.tiles });

            await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
            await page.getByRole('button', { name: 'Copy link' }).click();
            await expect(page.getByText('Link copied')).toBeVisible();
            expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(page.url());
        });
    }

    await test.step('the owner saves a style, which the colleague sees first', async () => {
        const { page } = owner;
        await page.goto(shared[0]!.url);
        await page.getByRole('link', { name: 'Edit map style' }).click();
        // The dataset page has a field of the same name, which would take the value while the style page loads.
        await expect(page.getByRole('button', { name: 'Save as default view' })).toBeVisible();
        await page.getByLabel('Lowest value').fill('300');
        await page.getByRole('button', { name: 'Save as default view' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');

        // A change that is not saved is not thrown away without a word.
        await page.getByLabel('Highest value').fill('2000');
        const asked = page.waitForEvent('dialog');
        const leaving = page.getByRole('link', { name: 'Back to the dataset' }).click();
        const question = await asked;
        expect(question.message()).toContain('not saved');
        await question.dismiss();
        await leaving;
        await expect(page).toHaveURL(/\/style$/);
        // Closing or reloading would ask as well, so the change is saved before going on.
        await page.getByRole('button', { name: 'Save as default view' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');

        await colleague.page.goto(shared[0]!.url);
        await expect(colleague.page.getByLabel('Lowest value')).toHaveValue('300');
    });

    for (const dataset of shared) {
        await test.step('the colleague sees the map', async () => {
            const tile = drawnTile(colleague.page, dataset.tiles);
            await colleague.page.goto(dataset.url);
            await seeMap(colleague.page, tile);
        });
    }

    await test.step('the owner corrects a file, and the colleague sees it once it is released', async () => {
        const { page } = owner;
        const { url, tiles } = shared[0]!;
        await page.goto(url);
        await page.getByRole('button', { name: 'Upload a corrected file' }).click();
        await page.getByLabel('Upload a corrected').setInputFiles(`${root}tests/data/${files[0]!.name}`);
        await page.getByLabel('What has changed?').fill('The heights were in feet');
        await page.getByRole('button', { name: 'Upload', exact: true }).click();
        // The page asks again by itself until the file is converted.
        await page.getByRole('link', { name: 'Check and release version 2' }).click({ timeout: 3 * 60_000 });
        await expect(page).toHaveURL(`${url}/versions/2`);

        const details = 'Details, citation and versions';
        await colleague.page.goto(url);
        await colleague.page.getByRole('button', { name: details }).click();
        await expect(colleague.page.getByRole('heading', { name: 'Version 1', exact: true })).toBeVisible();
        await expect(colleague.page.getByText('Version 2')).toHaveCount(0);

        await page.getByRole('button', { name: 'Release', exact: true }).click();
        await page.getByRole('button', { name: 'Release version 2' }).click();
        await page.getByRole('button', { name: details }).click();
        await expect(page.getByText(/\(Version 2\)\. .*\/versions\/2$/)).toBeVisible();

        const tile = drawnTile(colleague.page, tiles);
        await colleague.page.goto(url);
        await seeMap(colleague.page, tile);
        await colleague.page.getByRole('button', { name: details }).click();
        await expect(colleague.page.getByText('The heights were in feet').first()).toBeVisible();
        await colleague.page.getByRole('link', { name: 'Version 1', exact: true }).click();
        await expect(colleague.page).toHaveURL(/\/versions\/1$/);
        await colleague.page.getByRole('button', { name: details, expanded: false }).click();
        await expect(colleague.page.getByText(/\(Version 1\)\. .*\/versions\/1$/)).toBeVisible();
        await expect(colleague.page.getByRole('link', { name: 'Download', exact: true })).toBeVisible();
    });

    await test.step('a shared dataset, its access log and its style page fit a phone', async () => {
        const { page } = owner;
        await page.setViewportSize({ width: 360, height: 740 });
        const path = new URL(shared[0]!.url).pathname;
        await fits(page, path);
        // The long parts open on request, so that the file and the map are near the top.
        await expect(page.getByLabel('Email address')).toBeHidden();
        await page.getByRole('button', { name: 'Share with people' }).click();
        await expect(page.getByLabel('Email address')).toBeVisible();
        await expect(page.getByRole('button', { name: 'Delete the dataset' })).toBeHidden();
        await page.getByRole('button', { name: 'Withdraw or delete' }).click();
        await page.getByRole('button', { name: 'Delete the dataset' }).click();
        await expect(page.getByLabel('Type delete to confirm')).toBeVisible();
        // While the dialog is open, nothing behind it can be found.
        await page.getByRole('button', { name: 'Cancel' }).click();
        const style = await page.getByRole('link', { name: 'Edit map style' }).getAttribute('href');
        await fits(page, style!);
        // The map stays in sight while what draws it is set below.
        await page.getByRole('link', { name: 'Back to the dataset' }).scrollIntoViewIfNeeded();
        await expect(page.getByRole('region', { name: 'Map of the dataset' })).toBeInViewport({ ratio: 0.9 });
        await fits(page, `${path}/versions/1`);
        await fits(page, `${path}/log`);
        await expect(page.getByRole('cell', { name: 'colleague' }).first()).toBeVisible();
        await fits(page, `${path}/usage`);
        // The second file is a vector file, which has a table of its own.
        await fits(page, new URL(shared[1]!.url).pathname);
        await fits(page, (await page.getByRole('link', { name: 'Look at the table' }).getAttribute('href'))!);
    });
    expect([...owner.errors, ...colleague.errors]).toEqual([]);

    for (const dataset of shared) {
        await test.step('a third person finds nothing', async () => {
            const answer = await stranger.page.goto(dataset.url);
            expect(answer?.status()).toBe(404);
            await expect(stranger.page.getByRole('heading', { name: '404' })).toBeVisible();
            expect((await stranger.page.request.get(dataset.tile)).status()).toBe(404);
        });
    }

    await test.step('the owner lets everyone find a dataset, and the third person gets only its details', async () => {
        const { page } = owner;
        const { url, tile } = shared[1]!;
        const path = new URL(url).pathname;
        await fits(page, `${path}/project`);
        await page.getByRole('switch', { name: 'Everyone may find it' }).click();
        await expect(page.getByRole('heading', { name: 'What everyone will learn' })).toBeVisible();
        await page.getByLabel('Terms for those who ask').fill('Only for research.');
        await page.getByRole('button', { name: 'Save' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');

        await stranger.page.setViewportSize({ width: 360, height: 740 });
        await stranger.page.goto('/catalog');
        await stranger.page.getByRole('link', { name: /Europe.*On request/ }).first().click();
        await expect(stranger.page.getByText('You have to ask for this data')).toBeVisible();
        await fits(stranger.page, path);
        await expect(stranger.page.getByText('europe.gpkg')).toHaveCount(0);
        expect((await stranger.page.request.get(tile)).status()).toBe(404);
    });

    await test.step('the third person asks for access, and opens the dataset once the owner agrees', async () => {
        const { url, tile } = shared[1]!;
        const path = new URL(url).pathname;
        await stranger.page.goto(path);
        await stranger.page.getByLabel('What do you need it for?').fill('For my thesis');
        await stranger.page.getByRole('checkbox', { name: 'I accept these terms' }).click();
        await stranger.page.getByRole('button', { name: 'Ask for access' }).click();
        await expect(stranger.page.getByText('The owner has not answered yet.')).toBeVisible();
        await fits(stranger.page, '/access-requests');

        const { page } = owner;
        await fits(page, '/access-requests');
        await expect(page.getByText('“For my thesis”')).toBeVisible();
        await page.getByRole('button', { name: 'Grant access' }).click();
        await expect(page.getByText('No request waits for you.')).toBeVisible();

        expect((await stranger.page.goto(path))?.status()).toBe(200);
        await expect(stranger.page.getByText('You have to ask for this data')).toHaveCount(0);
        expect((await stranger.page.request.get(tile)).status()).toBe(200);
    });

    await test.step('a year of monthly maps plays, and a link shows the same map', async () => {
        const { page } = owner;
        await page.goto('/datasets/create');
        await page.getByLabel('Title').fill('Monthly');
        await page.getByLabel('Licence').selectOption('CC BY 4.0');
        await page.getByRole('button', { name: 'Create dataset' }).click();
        await expect(page.getByRole('heading', { name: 'Monthly' })).toBeVisible();
        await page
            .getByLabel('Upload a GeoTIFF, NetCDF, GeoPackage,')
            .setInputFiles({ name: 'monthly.nc', mimeType: 'application/x-netcdf', buffer: monthly() });
        await page.getByRole('button', { name: 'Upload', exact: true }).click();

        const slider = page.getByRole('slider', { name: 'Time step' });
        await expect(slider).toHaveAttribute('aria-valuetext', /^1980-01/);
        await page.getByRole('button', { name: 'Play' }).click();
        // It stops by itself at the last month.
        await expect(slider).toHaveValue('11');
        await expect(page.getByRole('button', { name: 'Play' })).toBeVisible();
        await slider.press('ArrowLeft');
        await expect(page).toHaveURL(/step=10/);
        await page.reload();
        await expect(slider).toHaveValue('10');

        await page.getByLabel('Variable').selectOption({ label: 'ice' });
        await expect(page.getByRole('status').filter({ hasText: 'ice, %' })).toBeVisible();
        await expect(page).toHaveURL(/variable=1&step=10/);
        const path = new URL(page.url()).pathname;
        await fits(page, path);
        await page.getByRole('link', { name: 'Edit map style' }).click();
        await expect(page.getByRole('button', { name: 'Save as default view' })).toBeVisible();
        await fits(page, new URL(page.url()).pathname);
    });

    await test.step('a website elsewhere shows the map of a public dataset, also on a phone', async () => {
        const { page } = owner;
        await page.goto('/datasets');
        await page.getByRole('link', { name: /Monthly/ }).first().click();
        await expect(page.getByRole('heading', { name: 'Monthly' })).toBeVisible();
        const path = new URL(page.url()).pathname;
        await page.goto(`${path}/project`);
        await page.getByRole('radio', { name: 'Everyone' }).click();
        await page.getByRole('checkbox', { name: /everyone may see and download it/ }).click();
        await page.getByRole('button', { name: 'Save' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');
        await page.setViewportSize({ width: 1280, height: 800 });
        await page.goto(path);
        const lines = await page.getByLabel('Lines of HTML').inputValue();

        await onAnotherWebsite(browser, lines);
    });

    await test.step('the owner makes a dashboard of the vector file, which works on a phone', async () => {
        await makesADashboard(owner.page, 'Europe');
    });

    await test.step('the owner tells a story of five sections, and reads it on a phone', async () => {
        await tellsAStory(owner.page, files[0]!.title);
    });

    await test.step('the owner makes a map of three datasets on a phone, and a guest opens it', async () => {
        const { page } = owner;
        await page.setViewportSize({ width: 360, height: 740 });
        await page.goto('/projects');
        await page.getByLabel('Name').fill('Open maps');
        await page.getByRole('button', { name: 'Create project' }).click();
        await expect(page.getByRole('heading', { name: 'Open maps', level: 1 })).toBeVisible();
        await page.getByText('Settings and members').click();
        await page.getByRole('radio', { name: 'Everyone' }).click();
        await page.getByRole('button', { name: 'Save access' }).click();
        await expect(page.getByRole('status')).toHaveText('Saved.');
        // What a guest may not open is left out, so the other two become public as well.
        for (const dataset of shared) {
            await page.goto(`${new URL(dataset.url).pathname}/project`);
            await page.getByRole('radio', { name: 'Everyone' }).click();
            await page.getByRole('checkbox', { name: /everyone may see and download it/ }).click();
            await page.getByRole('button', { name: 'Save' }).click();
            await expect(page.getByRole('status')).toHaveText('Saved.');
        }

        await page.goto('/datasets');
        await page.getByRole('link', { name: /Monthly/ }).first().click();
        await page.getByRole('button', { name: 'Use in a map' }).click();
        await expect(page).toHaveURL(/\/presentations\/[0-9a-f-]{36}\/edit$/);
        const map = new URL(page.url()).pathname.replace(/\/edit$/, '');
        for (const { title } of files) {
            await page.getByRole('button', { name: 'Add a dataset' }).click();
            await page.getByLabel('Search for a dataset').fill(title);
            await page.getByRole('button', { name: `Add ${title}` }).first().click();
            await expect(page.getByRole('button', { name: `Remove ${title}` })).toBeVisible();
            await expect(page.getByText('All changes are saved.')).toBeVisible();
        }
        await fits(page, `${map}/edit`);
        await page.getByRole('link', { name: 'Publish' }).click();
        await page.getByLabel('Project').selectOption('Open maps');
        await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
        await page.getByRole('button', { name: 'Publish', exact: true }).click();
        await expect(page.getByRole('status')).toHaveText('Published.');

        const context = await browser.newContext({ viewport: { width: 360, height: 740 }, hasTouch: true });
        try {
            const guest = await context.newPage();
            const tile = drawnTile(guest, /\/versions\/[^/]+\/(raster|vector)\/\d/);
            await fits(guest, map);
            await expect(guest.getByRole('heading', { name: 'Monthly', level: 1 })).toBeVisible();
            await expect(guest.locator('canvas')).toBeVisible();
            await tile;
            for (const title of ['Monthly', ...files.map((file) => file.title)]) {
                await expect(guest.getByRole('link', { name: title, exact: true })).toBeVisible();
            }
        } finally {
            await context.close();
        }
    });

    await test.step('everyone gets a map once someone has looked at it', async () => {
        await reviewsAMap(browser, owner.page, colleague, 'Monthly');
    });
});

/** Writes and publishes a story as its author does, then reads it: the map and its layers follow the sections. */
async function tellsAStory(page: Page, dataset: string) {
    await page.setViewportSize({ width: 360, height: 740 });
    await page.goto('/projects');
    await page.getByLabel('Name').fill('Floods');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('heading', { name: 'Floods', level: 1 })).toBeVisible();

    await page.goto('/presentations');
    await page.getByRole('radio', { name: 'Story' }).click();
    await page.getByLabel('Title', { exact: true }).fill('Where the water went');
    await page.getByRole('button', { name: 'Create draft' }).click();
    await expect(page.getByLabel('Title')).toHaveValue('Where the water went');
    await page.getByRole('button', { name: 'Add a dataset' }).click();
    await page.getByRole('button', { name: `Add ${dataset}` }).click();
    for (let number = 1; number <= 5; number++) {
        await page.getByRole('button', { name: 'Add a section' }).click();
        await page.getByLabel('Text of the section').fill(`# Part ${number}`);
    }
    // The last section shows no layer.
    await page.getByRole('group', { name: 'The map here' }).getByRole('checkbox', { name: dataset }).click();
    await expect(page.getByText('All changes are saved.')).toBeVisible();
    await accessible(page);
    const draft = new URL(page.url()).pathname;
    await fits(page, draft);

    await page.goto(draft.replace(/edit$/, 'publish'));
    await page.getByLabel('Project').selectOption('Floods');
    await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Published.' })).toBeVisible();
    await fits(page, draft.replace(/\/edit$/, ''));

    const current = page.locator('[aria-current="step"]');
    await expect(current).toHaveAccessibleName('Section 1');
    await page.getByText('Legend').click();
    const layer = page.getByRole('list', { name: 'Layers' }).getByRole('checkbox', { name: dataset });
    await expect(layer).toBeChecked();
    for (let number = 2; number <= 5; number++) {
        await page.getByRole('button', { name: 'Next', exact: true }).click();
        await expect(current).toHaveAccessibleName(`Section ${number}`);
    }
    await expect(layer).not.toBeChecked();
    // The buttons are in sight, so the page stays where it is when the keyboard gets to one.
    const before = await page.evaluate(() => window.scrollY);
    await page.getByRole('button', { name: 'Previous', exact: true }).focus();
    expect(await page.evaluate(() => window.scrollY)).toBe(before);
    // A link opens the story at its section.
    await expect(page).toHaveURL(/#section-/);
    await page.reload();
    await expect(current).toHaveAccessibleName('Section 5');
}

/** A finger that moves up across the middle of this box. */
async function swipeUp(session: CDPSession, box: { x: number; y: number; width: number; height: number }) {
    const x = box.x + box.width / 2;
    // The top of the box may be out of sight by now.
    const y = Math.max(box.y + box.height / 2, 20);
    await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    for (let step = 1; step <= 10; step++) {
        await session.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x, y: y - step * 20 }] });
    }
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
}

/** Puts the lines into a page of another address, and looks at it as someone on a phone would. */
async function onAnotherWebsite(browser: Browser, lines: string) {
    const website = createServer((_request, response) => {
        response.setHeader('content-type', 'text/html');
        response.end(
            `<!doctype html><meta name="viewport" content="width=device-width">${lines}<div style="height: 2000px"></div>`,
        );
    });
    await new Promise<void>((resolve) => website.listen(0, '127.0.0.1', resolve));
    const context = await browser.newContext({ viewport: { width: 360, height: 740 }, hasTouch: true });
    try {
        const page = await context.newPage();
        const errors: string[] = [];
        page.on('pageerror', (error) => errors.push(error.message));
        const tile = drawnTile(page, /\/embed\/versions\/[^/]+\/raster\/\d/);
        await page.goto(`http://127.0.0.1:${(website.address() as AddressInfo).port}/`);

        const frame = page.frameLocator('iframe');
        await expect(frame.getByRole('region', { name: 'Map of the dataset' }).locator('canvas')).toBeVisible();
        await tile;
        await expect(frame.getByRole('slider', { name: 'Time step' })).toBeVisible();
        await expect(frame.getByRole('link', { name: 'Monthly' })).toBeVisible();
        expect(await frame.locator('html').evaluate((html) => html.scrollWidth - html.clientWidth)).toBeLessThanOrEqual(0);

        // One finger on the map scrolls the website, not the map. A frame that is too low for all of it scrolls to
        // its own end first, so it can take a second swipe.
        const map = frame.getByRole('region', { name: 'Map of the dataset' });
        const session = await context.newCDPSession(page);
        await expect
            .poll(async () => {
                await swipeUp(session, (await map.boundingBox())!);
                return page.evaluate(() => window.scrollY);
            })
            .toBeGreaterThan(50);

        await page.goto((await page.locator('iframe').getAttribute('src'))!);
        await expect(page.getByRole('slider', { name: 'Time step' })).toBeVisible();
        await accessible(page);
        expect(errors).toEqual([]);
    } finally {
        await context.close();
        website.close();
    }
}

async function fits(page: Page, path: string) {
    expect((await page.goto(path))?.status(), path).toBe(200);
    await expect(page.getByRole('heading').first()).toBeVisible();
    const over = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(over, `${path} scrolls sideways`).toBeLessThanOrEqual(0);
    await accessible(page);
}

/** Makes a draft and publishes it in a project of its own. */
async function makesAMap(page: Page) {
    await page.goto('/projects');
    await page.getByLabel('Name').fill('Snow');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('heading', { name: 'Snow', level: 1 })).toBeVisible();

    await fits(page, '/presentations');
    await page.getByLabel('Title').fill(`Where_it_snows_${'every_winter_'.repeat(8)}`);
    await page.getByRole('button', { name: 'Create draft' }).click();
    await expect(page).toHaveURL(/\/presentations\/[0-9a-f-]{36}\/edit$/);
    const draft = new URL(page.url()).pathname;
    await fits(page, draft);
    await fits(page, draft.replace(/edit$/, 'publish'));
    await page.getByLabel('Project').selectOption('Snow');
    await expect(page.getByText('Only you will see it')).toBeVisible();
    await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
    await accessible(page);
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.getByRole('status')).toHaveText('Published.');
    await fits(page, draft.replace(/\/edit$/, ''));
    await fits(page, '/presentations');
}

/** A dashboard with a chart, a text and a map, as its author and then as its readers see it. */
async function makesADashboard(page: Page, dataset: string) {
    await page.setViewportSize({ width: 360, height: 740 });
    await page.goto('/projects');
    await page.getByLabel('Name').fill('Numbers');
    await page.getByRole('button', { name: 'Create project' }).click();
    await expect(page.getByRole('heading', { name: 'Numbers', level: 1 })).toBeVisible();
    await page.goto('/presentations');
    await page.getByRole('radio', { name: 'Dashboard' }).click();
    await page.getByLabel('Title').fill(`How_much_it_snows_${'every_winter_'.repeat(8)}`);
    await page.getByRole('button', { name: 'Create draft' }).click();
    await expect(page).toHaveURL(/\/presentations\/[0-9a-f-]{36}\/edit$/);
    const draft = new URL(page.url()).pathname;
    await page.getByRole('button', { name: 'Add a number or chart' }).click();
    await page.getByRole('button', { name: `Add ${dataset}` }).click();
    await page.getByLabel('Layer', { exact: true }).selectOption('places');
    await page.getByRole('button', { name: 'Add a text' }).click();
    await page.getByRole('textbox', { name: 'Text' }).last().fill('All places have **more than** a few people.');
    await page.getByRole('button', { name: 'Add a map' }).click();
    await page.getByRole('button', { name: 'Add a dataset' }).click();
    await page.getByRole('button', { name: `Add ${dataset}` }).click();
    await expect(page.getByText('All changes are saved.')).toBeVisible();
    await fits(page, draft);
    await page.goto(draft.replace(/edit$/, 'publish'));
    await page.getByLabel('Project').selectOption('Numbers');
    await page.getByRole('checkbox', { name: 'I have checked who can read it' }).click();
    await page.getByRole('button', { name: 'Publish', exact: true }).click();
    await expect(page.getByText('Published.')).toBeVisible();
    await fits(page, draft.replace(/\/edit$/, ''));
    await expect(page.getByText('more than')).toBeVisible();
    // The number of the rows, answered from the file.
    await expect(page.getByRole('figure')).toContainText('48');
}

test('no page scrolls sideways on a phone', async ({ browser }) => {
    // One account with a long name, as an administrator: registration allows only a few a minute.
    const { page, email } = await account(browser, 'maximiliana-featherstonehaugh-westmoreland');
    await page.setViewportSize({ width: 360, height: 740 });
    execFileSync('docker', ['compose', 'exec', '-T', 'app', 'geotrove', 'accounts:admin', email], { cwd: root });

    await page.goto('/datasets/create');
    await page.getByLabel('Title').fill(`Snow_depth_${'measured_every_winter_'.repeat(5)}`);
    await page.getByLabel('Licence').selectOption('other');
    await page
        .getByLabel('Name of the licence')
        .fill('Creative Commons Attribution-NonCommercial-ShareAlike 4.0 International');
    await page.getByRole('button', { name: 'Create dataset' }).click();
    await expect(page).toHaveURL(/\/datasets\/[0-9a-f-]{36}$/);
    const dataset = new URL(page.url()).pathname;

    for (const path of [dataset, `${dataset}/edit`, `${dataset}/log`, '/datasets', '/datasets/create']) {
        await fits(page, path);
    }
    const others = ['/catalog', '/tokens', '/imports/zenodo', '/projects', '/proposals', '/reports', '/reports/mine', '/account', '/help', '/privacy'];
    for (const path of others) {
        await fits(page, path);
    }
    await makesAMap(page);
    // A token is shown once, so its button may say "Copied" only when it was.
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
    await page.goto('/tokens');
    await page.getByRole('textbox', { name: 'Name' }).fill('phone');
    await page.getByRole('button', { name: 'Create token' }).click();
    const token = page.getByRole('textbox', { name: 'Token', exact: true });
    const copy = page.getByRole('button', { name: 'Copy', exact: true });
    await copy.click();
    await expect(page.getByText('Copied', { exact: true })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await token.inputValue());
    await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
    await copy.click();
    await expect(page.getByText('did not copy it')).toBeVisible();
    await expect(page.getByText('Copied', { exact: true })).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    // On a phone the list of the catalog lies over its map, and each filter opens its own field.
    await page.goto('/catalog');
    const map = page.getByRole('region', { name: 'Map of dataset outlines' });
    await expect(map).toBeVisible();
    await page.getByRole('button', { name: 'Dates' }).click();
    await page.getByLabel('Data from').fill('1801-01-01');
    await page.getByLabel('Data to').fill('1802-01-01');
    await page.getByRole('button', { name: 'Apply' }).click();
    await expect(page.getByRole('button', { name: 'Dates: 1801–1802' })).toBeVisible();
    await expect(page.getByText('Nothing matches.')).toBeVisible();
    await page.getByRole('link', { name: 'Clear filters' }).click();
    // The whole list can be reached, although it starts below the map.
    const listed = page.getByRole('link', { name: /Snow_depth/ });
    await listed.scrollIntoViewIfNeeded();
    await expect(listed).toBeInViewport({ ratio: 1 });
    await page.getByRole('button', { name: 'Type' }).click();
    await page.getByRole('menuitemradio', { name: 'Photos' }).click();
    await expect(page).toHaveURL(/kind=images/);
    await expect(page.getByRole('button', { name: 'Type: Photos' })).toBeVisible();

    await page.goto('/datasets');
    const found = page.getByRole('link', { name: /Snow_depth/ });
    await page.getByLabel('Search your datasets').fill('no such title');
    await expect(found).toHaveCount(0);
    await page.getByLabel('Search your datasets').fill('snow_DEPTH');
    await expect(found).toBeVisible();
    for (const path of ['/admin', '/admin/accounts', '/admin/storage', '/admin/usage', '/admin/conversions', '/admin/settings', '/admin/groups', '/admin/reports']) {
        await fits(page, path);
        // The tabs wrap, so that each screen is in sight.
        const tabs = page.getByRole('navigation', { name: 'Administration' }).getByRole('link');
        await expect(tabs).not.toHaveCount(0);
        for (const tab of await tabs.all()) {
            await expect(tab).toBeInViewport({ ratio: 1 });
        }
    }

    // Leaving in the middle of an upload would stop it, so the page asks first.
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.goto(dataset);
    // Only a wide screen shows the menu beside the page.
    const menu = page.getByRole('navigation', { name: 'Menu' });
    await expect(menu).toBeVisible();
    await accessible(page);
    await menu.getByRole('button', { name: 'Language: English' }).click();
    await expect(page.getByRole('menuitemradio', { name: 'English' })).toBeChecked();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menuitemradio')).toHaveCount(0);
    // However low the window, the way out stays in sight.
    await page.setViewportSize({ width: 1280, height: 480 });
    await expect(menu.getByRole('button').last()).toBeInViewport({ ratio: 1 });
    await menu.getByRole('button').last().click();
    await expect(page.getByRole('menuitem', { name: 'Log out' })).toBeVisible();
    await page.keyboard.press('Escape');
    await page.setViewportSize({ width: 1280, height: 720 });
    // Parts that never arrive keep the upload running.
    await page.route('**/*', (route) => (route.request().method() === 'PUT' ? undefined : route.fallback()));
    await page.getByLabel('Upload a GeoTIFF, NetCDF, GeoPackage,').setInputFiles(`${root}tests/data/${files[0]!.name}`);
    await page.getByRole('button', { name: 'Upload', exact: true }).click();
    await expect(page.getByText(/^Uploading/)).toBeVisible();
    const asked = page.waitForEvent('dialog');
    const leaving = page.getByRole('link', { name: 'Catalog' }).first().click();
    const question = await asked;
    expect(question.message()).toContain('still uploading');
    await question.dismiss();
    await leaving;
    expect(new URL(page.url()).pathname).toBe(dataset);
    // Back on a phone or in the browser asks too.
    const askedAgain = page.waitForEvent('dialog');
    await page.evaluate(() => window.history.back());
    await (await askedAgain).dismiss();
    await expect(page).toHaveURL(new RegExp(`${dataset}$`));
    await expect(page.getByText(/^Uploading/)).toBeVisible();
});

test('the pages for someone who is not logged in', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    for (const path of ['/', '/login', '/register', '/forgot-password', '/catalog', '/help', '/privacy']) {
        await fits(page, path);
    }
});
