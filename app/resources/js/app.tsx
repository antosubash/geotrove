import '../css/app.css';
// First, so that it hears of Back before Inertia does.
import '@/lib/back-button';
import { FluxProvider } from '@fluxui-dev/react/inertia';
import { createInertiaApp, router } from '@inertiajs/react';

void createInertiaApp({
    serverHead: true,
    progress: {
        color: 'var(--color-accent-content)',
    },
    withApp: (app) => <FluxProvider>{app}</FluxProvider>,
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
