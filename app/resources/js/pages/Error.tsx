import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';

import StartLink from '@/components/StartLink';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <main className="flex min-h-dvh flex-col items-center justify-center gap-4 bg-zinc-50 p-6 text-center dark:bg-zinc-900">
            <Head title={error.message} />

            <StartLink />
            <Heading size="xl" level={1}>
                {error.status}
            </Heading>
            <Text>{error.message}</Text>

            {/* Everyone sees this link, so the page says nothing about whether something is hidden here. */}
            {error.status === 404 && <Link href="/login">Log in to see more</Link>}
        </main>
    );
}
