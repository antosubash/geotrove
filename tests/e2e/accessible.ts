// The automatic part of accessibility: names, landmarks, contrast and the like. It does not replace
// trying a page with a keyboard or a screen reader.
import { AxeBuilder } from '@axe-core/playwright';
import { expect, type Page } from '@playwright/test';

/** Fails with what is wrong on the page as it is now, in the light and in the dark. */
export async function accessible(page: Page) {
    for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme });
        // The page follows a moment later.
        const root = page.locator('html');
        await (colorScheme === 'dark' ? expect(root).toHaveClass(/\bdark\b/) : expect(root).not.toHaveClass(/\bdark\b/));
        const { violations } = await new AxeBuilder({ page })
            // It takes the initials in an avatar for words, which the button's name, the full one, lacks.
            .disableRules('label-content-name-mismatch')
            .analyze();
        const found = violations.flatMap((rule) => rule.nodes.map((node) => `${rule.id}: ${node.html}`));
        expect(found, `${page.url()} in the ${colorScheme}`).toEqual([]);
    }
    await page.emulateMedia({ colorScheme: null });
}
