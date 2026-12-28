import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import StartLink from '@/components/StartLink';
import { msg, t } from '@/lib/i18n';

// What Laravel says when a page gives no words of its own. Listed, so that the check finds their German texts.
export const STANDARD_MESSAGES = [
    msg('Forbidden'),
    msg('Not Found'),
    msg('CSRF token mismatch.'),
    msg('Your two-factor settings changed. Please try again.'),
    msg('Too Many Requests'),
    msg('Server Error'),
    msg('Service Unavailable'),
];

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <main className="flex min-h-dvh flex-col items-center justify-center gap-4 bg-zinc-50 p-6 text-center dark:bg-zinc-900">
            <Head title={t(error.message)} />

            <StartLink />
            <Heading size="xl" level={1}>
                {error.status}
            </Heading>
            <Text>{t(error.message)}</Text>

            {/* Everyone sees this link, so the page says nothing about whether something is hidden here. */}
            {error.status === 404 && <Link href="/login">{t('Log in to see more')}</Link>}
        </main>
    );
}
