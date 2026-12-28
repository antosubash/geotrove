import { defineConfig } from '@playwright/test';

// Needs a running `docker compose up -d --wait` started from the root of the repository.
export default defineConfig({
    testDir: '.',
    testMatch: '*.spec.ts',
    globalSetup: './setup.ts',
    // Converting two files and drawing their maps takes a while on a small machine.
    timeout: 5 * 60_000,
    expect: { timeout: 2 * 60_000 },
    use: { baseURL: process.env.APP_URL ?? 'http://localhost:8000' },
});
