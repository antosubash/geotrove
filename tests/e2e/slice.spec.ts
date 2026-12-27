// The whole first slice in a browser: upload, convert, draw, share, and refuse everyone else.
import { expect, test, type Page } from '@playwright/test';

import { account, root } from './accounts.ts';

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
            await page.getByLabel('Licence').fill('CC BY 4.0');
            await page.getByRole('button', { name: 'Create dataset' }).click();
            await expect(page.getByRole('heading', { name: file.title })).toBeVisible();

            const tile = drawnTile(page, file.tiles);
            await page.getByLabel('Upload a GeoTIFF or GeoPackage').setInputFiles(`${root}tests/data/${file.name}`);
            await page.getByRole('button', { name: 'Upload', exact: true }).click();
            // The page asks again by itself until the file is converted.
            const drawn = await seeMap(page, tile);
            await expect(page.getByRole('link', { name: 'Download' })).toBeVisible();

            await page.getByLabel('Email address').fill(colleague.email);
            await page.getByRole('button', { name: 'Share', exact: true }).click();
            await expect(page.getByRole('button', { name: 'Remove access for colleague' })).toBeVisible();
            shared.push({ url: page.url(), tile: drawn, tiles: file.tiles });
        });
    }

    await test.step('the owner saves a style, which the colleague sees first', async () => {
        const { page } = owner;
        await page.goto(shared[0]!.url);
        await page.getByRole('link', { name: 'Edit map style' }).click();
        await page.getByLabel('Lowest value').fill('300');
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
    expect([...owner.errors, ...colleague.errors]).toEqual([]);

    for (const dataset of shared) {
        await test.step('a third person finds nothing', async () => {
            const answer = await stranger.page.goto(dataset.url);
            expect(answer?.status()).toBe(404);
            await expect(stranger.page.getByRole('heading', { name: '404' })).toBeVisible();
            expect((await stranger.page.request.get(dataset.tile)).status()).toBe(404);
        });
    }
});
