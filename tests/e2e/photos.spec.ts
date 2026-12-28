// A collection of photos in a browser: upload an archive, cover what must not be seen, see it on a map, and refuse everyone else.
import { expect, type Page, test } from '@playwright/test';

import { accessible } from './accessible.ts';
import { account, root } from './accounts.ts';
import { archiveOf, type Place } from './photos.ts';

const centre: Place = [16.37, 48.21];
// A ring around some photos at one place, so that the map has them right in its middle.
const ring = Array.from({ length: 192 }, (_, index): Place => {
    const angle = (index / 192) * 2 * Math.PI;

    return [centre[0] + 0.03 * Math.cos(angle), centre[1] + 0.02 * Math.sin(angle)];
});
const places = [...ring, ...Array.from({ length: 6 }, () => centre), null, null];

test('only the owner of 200 photos sees them on a map', async ({ browser }) => {
    const owner = await account(browser, 'photographer');
    const stranger = await account(browser, 'curious');
    const { page } = owner;

    // Before the 200 photos, which would keep the models busy.
    await test.step('a number plate in a photo gets covered', async () => {
        const archive = archiveOf(`${root}tests/data/images/drawn-street.jpg`, [centre, centre]);
        await upload(page, 'Old town', archive.path);
        await expect(page.getByText('It can miss some, so look at every photo yourself.')).toBeVisible();
        archive.remove();
        // The drawing holds a person under an umbrella and a car from the side.
        await page.getByRole('link', { name: 'Check the photos' }).click();
        await expect(page.getByText('There is a person, but no face was found')).toBeVisible();
        expect(Math.max(...(await colourAt(page, 0.43, 0.763)))).toBeLessThan(24);
    });

    await test.step('a double click deletes one photo and not the next one too', async () => {
        await expect(async () => {
            await page.reload();
            await expect(page.getByRole('link', { name: 'To check 2' })).toBeVisible({ timeout: 1000 });
        }).toPass();
        await page.getByRole('button', { name: /^Delete photo-/ }).click();
        // The page counts the photo as deleted before the server has answered.
        const stored = page.waitForResponse((answer) => answer.request().method() === 'DELETE');
        await page.getByRole('button', { name: 'Delete for good' }).dblclick();
        await expect(page.getByRole('link', { name: 'To check 1' })).toBeVisible();
        expect((await stored).status()).toBe(204);
        await page.reload();
        await expect(page.getByRole('link', { name: 'To check 1' })).toBeVisible();
        await expect(page.getByRole('link', { name: 'Withheld 0' })).toBeVisible();
    });

    await test.step('the owner checks the photo with a key, and withholds it', async () => {
        const photo = page.getByRole('region', { name: 'Photo to check' });
        await expect(photo.getByRole('img')).toHaveJSProperty('complete', true);
        await accessible(page);
        // A key that comes too soon is ignored, so that nobody approves a photo unseen.
        await expect(async () => {
            await photo.press('Enter', { timeout: 1000 });
            await expect(page.getByText('There is no photo left to check.')).toBeVisible({ timeout: 1000 });
        }).toPass();
        await page.getByRole('link', { name: 'Checked 1' }).click();
        // Until the next list is there, a key goes to the old one, which is at its end.
        await expect(photo.getByRole('img')).toHaveJSProperty('complete', true);
        await page.getByRole('button', { name: 'Cover more' }).click();
        // No other button takes its place under the finger or the key.
        await page.getByRole('button', { name: 'Cancel' }).press('Enter');
        await expect(photo).toBeFocused();
        await page.getByRole('button', { name: 'Cover more' }).click();
        await page.getByRole('button', { name: 'Add a place' }).click();
        // The new place has the focus, and removing one leaves it on the other.
        await page.getByRole('button', { name: 'Add a place' }).click();
        await expect(page.getByRole('button', { name: /^Place 2 of 2/ })).toBeFocused();
        await page.getByRole('button', { name: /^Place 1 of 2/ }).press('Delete');
        await expect(page.getByRole('button', { name: /^Place 1 of 1/ })).toBeFocused();
        await accessible(page);
        await page.getByRole('button', { name: 'Cover this place' }).click();
        // From this moment on it is not checked any more, and comes back once the place is covered.
        await expect(page.getByRole('link', { name: 'Checked 0' })).toBeVisible();
        await expect(async () => {
            await page.goto(page.url().replace('show=checked', 'show=open'));
            await expect(page.getByRole('link', { name: 'To check 1' })).toBeVisible({ timeout: 1000 });
        }).toPass();
        expect(Math.max(...(await colourAt(page, 0.5, 0.5)))).toBeLessThan(24);
        await photo.press('w');
        await expect(page.getByRole('link', { name: 'Withheld 1' })).toBeVisible();
        await page.getByRole('link', { name: 'Back to the collection' }).click();
        await expect(page.getByText('No photo is left to check.')).toBeVisible();
        await remove(page);
    });

    await test.step('the owner uploads an archive', async () => {
        const archive = archiveOf(`${root}tests/data/images/numbered-doors.jpg`, places);
        await upload(page, 'Ring road', archive.path);
        // The page asks again by itself until the photos are stored.
        await expect(page.getByText('198 photos on the map')).toBeVisible();
        await expect(page.getByText('2 photos did not say where they were taken.')).toBeVisible();
        archive.remove();
    });

    const map = page.getByRole('region', { name: 'Map of the photos' });
    let photo = '';
    await test.step('a tap on the map opens the photos of that place', async () => {
        const opened = page.getByRole('region', { name: 'Photo', exact: true });
        // The dots appear a moment after the map.
        await expect(async () => {
            await map.click();
            await expect(opened.getByText('1 of 6 here')).toBeVisible({ timeout: 2000 });
        }).toPass();
        const image = opened.getByRole('img');
        await expect(image).toHaveJSProperty('complete', true);
        expect(await image.evaluate((element: HTMLImageElement) => element.naturalWidth)).toBeGreaterThan(0);
        photo = (await image.getAttribute('src'))!;
        await opened.getByRole('button', { name: 'Next photo' }).click();
        await expect(opened.getByText('2 of 6 here')).toBeVisible();
        // With the map, a photo and the lists on the page.
        await accessible(page);
    });

    await test.step('a photo also opens without a pointer, from the list', async () => {
        const opened = page.getByRole('region', { name: 'Photo', exact: true });
        // The photo that the dot showed first is still the key of it, and was stepped past.
        await page.getByRole('button', { name: 'List the photos on this part of the map' }).press('Enter');
        const listed = page.getByRole('button', { name: /^photo-\d+\.jpg/ }).first();
        await listed.press('Enter');
        await expect(opened).toBeFocused();
        await expect(opened.getByText('1 of 198 here')).toBeVisible();
        await opened.getByRole('button', { name: 'Close the photo' }).press('Enter');
        await expect(listed).toBeFocused();
    });

    await test.step('the owner places a photo that has no place', async () => {
        await page.getByRole('button', { name: 'Place photo-199.jpg on the map' }).click();
        await map.click();
        // The tap filled in the place.
        await expect(page.getByLabel('Latitude')).toHaveValue(/^48\.2/);
        await page.getByRole('button', { name: 'Save place' }).click();
        await expect(page.getByText('199 photos on the map')).toBeVisible();
        await expect(page.getByText('1 photo did not say where it was taken.')).toBeVisible();
    });
    expect(owner.errors).toEqual([]);

    await test.step('someone else finds nothing', async () => {
        expect((await stranger.page.goto(page.url()))?.status()).toBe(404);
        for (const address of [photo, photo.replace('medium', 'original'), `${page.url()}/images.geojson`]) {
            expect((await stranger.page.request.get(address)).status()).toBe(404);
        }
    });

    // Which also spares the models the rest of the photos.
    await test.step('the owner deletes the photos', async () => {
        await remove(page);
    });
});

/** Creates a collection and gives it an archive. */
async function upload(page: Page, title: string, archive: string) {
    await page.goto('/datasets/create');
    await page.getByRole('radio', { name: 'Photos' }).click();
    await page.getByLabel('Title').fill(title);
    await page.getByLabel('Licence').selectOption('CC-BY-4.0');
    await page.getByRole('checkbox', { name: 'I may upload these photos' }).click();
    await page.getByRole('button', { name: 'Create dataset' }).click();
    await expect(page.getByRole('heading', { name: title })).toBeVisible();
    await page.getByLabel('Upload a zip archive of JPEG photos').setInputFiles(archive);
    await page.getByRole('button', { name: 'Upload', exact: true }).click();
}

/** Red, green and blue at a place in the photo that is being checked. */
async function colourAt(page: Page, x: number, y: number): Promise<number[]> {
    const address = await page.getByRole('link', { name: 'Open in full size' }).getAttribute('href');

    return page.evaluate(
        async ([address, x, y]) => {
            const photo = await createImageBitmap(await (await fetch(address)).blob());
            const canvas = new OffscreenCanvas(photo.width, photo.height).getContext('2d')!;
            canvas.drawImage(photo, 0, 0);

            return [...canvas.getImageData(photo.width * x, photo.height * y, 1, 1).data].slice(0, 3);
        },
        [address!, x, y] as const,
    );
}

async function remove(page: Page) {
    await page.getByRole('button', { name: 'Delete the collection' }).click();
    await page.getByLabel('Type delete to confirm').fill('delete');
    await page.getByRole('button', { name: 'Delete for good' }).click();
    await expect(page).not.toHaveURL(/\/datasets\/[0-9a-f-]{36}/);
}
