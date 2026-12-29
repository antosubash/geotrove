import '../css/app.css';
// First, so that it hears of Back before Inertia does.
import '@/lib/back-button';
import { FluxProvider } from '@fluxui-dev/react/inertia';
import { createInertiaApp, router } from '@inertiajs/react';

import { currentLanguage, loadLanguage } from '@/lib/i18n';

// The server writes the language into the page. Its texts are needed before the first page is drawn.
// Without a browser, as when the development server warms up, there is no page to read it from.
void loadLanguage(typeof document === 'undefined' ? 'en' : document.documentElement.lang).then(() =>
    createInertiaApp({
        serverHead: true,
        progress: {
            color: 'var(--color-accent-content)',
        },
        withApp: (app) => <FluxProvider>{app}</FluxProvider>,
    }),
);

// The language can change without a new page, by signing in or by the choice itself. Then everything is drawn anew.
router.on('success', (event) => {
    const { locale } = event.detail.page.props as { locale?: string };
    if (locale && locale !== currentLanguage()) {
        window.location.reload();
    }
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
