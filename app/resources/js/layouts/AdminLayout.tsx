import { Heading, Navbar } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { msg, t } from '@/lib/i18n';
import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';

const SCREENS = [
    [msg('Overview'), '/admin'],
    [msg('Accounts'), '/admin/accounts'],
    [msg('Datasets'), '/admin/datasets'],
    [msg('Groups'), '/admin/groups'],
    [msg('Reports'), '/admin/reports'],
    [msg('Storage'), '/admin/storage'],
    [msg('Usage'), '/admin/usage'],
    [msg('Failed conversions'), '/admin/conversions'],
    [msg('Settings'), '/admin/settings'],
];

export default function AdminLayout({ title, children }: { title: string; children: ReactNode }) {
    const { url, props } = usePage();

    return (
        <AppLayout>
            <Head title={title} />

            <div className="max-w-5xl">
                <Heading size="xl" level={1}>
                    {t('Administration')}
                </Heading>
                {/* Wraps, so that no screen, the current one included, is out of sight on a phone. */}
                <Navbar aria-label={t('Administration')} className="mt-2 mb-6 flex-wrap gap-y-4">
                    {SCREENS.map(([name, href]) => (
                        <Navbar.Item key={href} href={href} current={isCurrent(url, href)}>
                            {t(name)}
                        </Navbar.Item>
                    ))}
                </Navbar>

                <Status message={props.status} className="mb-6 wrap-anywhere" />

                {children}
            </div>
        </AppLayout>
    );
}

/** Also on the pages below a screen. */
function isCurrent(url: string, href: string): boolean {
    const path = url.split('?')[0];

    return path === href || (href !== '/admin' && path.startsWith(`${href}/`));
}
