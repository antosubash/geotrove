// Takes the pictures of the user guide: `npm run guide`. CHROMIUM names a browser to use instead of Playwright's.
import { defineConfig } from '@playwright/test';

import config from './playwright.config.ts';

export default defineConfig({
    ...config,
    testMatch: 'guide.shots.ts',
    timeout: 30 * 60_000,
    expect: { timeout: 60_000 },
    use: { ...config.use, actionTimeout: 60_000, launchOptions: { executablePath: process.env.CHROMIUM } },
});
