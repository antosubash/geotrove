import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';

/** Pages of the project, not of this app: plain links, which Inertia does not follow. */
const PROJECT = 'https://github.com/antosubash/geotrove';

export default function Help({ contact, version }: { contact: string | null; version: string }) {
    const { institute } = usePage().props;

    return (
        <AppLayout>
            <Head title="Help" />

            <div className="flex max-w-xl flex-col gap-8">
                <div>
                    <Heading size="xl" level={1}>
                        Help
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        This is where {institute?.name ?? 'your institute'} keeps its map data, decides who sees it, and
                        shows it. It runs on Geotrove, which is open source.
                    </Text>
                </div>

                <section className="flex flex-col gap-2">
                    <Heading level={2}>How to use it</Heading>
                    <Text>
                        The <Link render={<a href={`${PROJECT}/blob/main/docs/guide.md`} />}>user guide</Link> shows how
                        to upload, share, publish and download data.
                    </Text>
                </section>

                {contact && (
                    <section className="flex flex-col gap-2">
                        <Heading level={2}>Whom to ask</Heading>
                        <Text className="whitespace-pre-line wrap-anywhere">{contact}</Text>
                    </section>
                )}

                <section className="flex flex-col gap-2">
                    <Heading level={2}>Your personal data</Heading>
                    <Text>
                        The <Link href="/privacy">privacy page</Link> says what is stored about you, and who sees it.
                    </Text>
                </section>

                <Text size="sm">
                    Version {version}. <Link render={<a href={PROJECT} />}>Source code</Link>
                </Text>
            </div>
        </AppLayout>
    );
}
