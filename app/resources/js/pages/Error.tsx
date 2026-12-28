import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import StartLink from '@/components/StartLink';
import { msg, t } from '@/lib/i18n';

// Laravel shows the usual name of each status, and its own words only for a 403. Listed, so that the check finds
// their German texts.
export const STANDARD_MESSAGES = [
    msg('Forbidden'),
    // A form that waited until its session ended.
    msg('CSRF token mismatch.'),
    msg('Origin mismatch.'),
    msg('This action is unauthorized.'),
    msg('Not Found'),
    msg('Method Not Allowed'),
    msg('Conflict'),
    msg('Gone'),
    msg('Content Too Large'),
    msg('Unprocessable Content'),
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
