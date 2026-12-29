import { expect, it } from 'vite-plus/test';

// The development server runs the app's entry without a browser to warm up, so loading this must not need one.
it('loads where there is no window', async () => {
    expect(typeof window).toBe('undefined');
    await expect(import('./back-button')).resolves.toBeDefined();
});
