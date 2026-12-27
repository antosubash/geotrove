import { Button, Heading, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import Mark from '@/components/Mark';

export default function Welcome() {
    const { name, auth, registration_open } = usePage().props;

    return (
        <main className="flex min-h-dvh flex-col items-center justify-center gap-6 bg-zinc-50 p-6 text-center dark:bg-zinc-900">
            <Head title="Welcome" />

            <Mark className="size-16" />
            <Heading size="2xl" level={1}>
                {name}
            </Heading>
            <Text className="max-w-md">Keep, control and show public and private map data in one place.</Text>

            <div className="flex gap-2">
                {auth.user ? (
                    <Button href="/datasets" variant="primary">
                        Go to datasets
                    </Button>
                ) : (
                    <>
                        <Button href="/login" variant="primary">
                            Log in
                        </Button>
                        {registration_open && <Button href="/register">Register</Button>}
                    </>
                )}
            </div>
        </main>
    );
}
