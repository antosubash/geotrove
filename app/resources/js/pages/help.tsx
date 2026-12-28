import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';
import { rich, t } from '@/lib/i18n';

/** Pages of the project, not of this app: plain links, which Inertia does not follow. */
const PROJECT = 'https://github.com/antosubash/geotrove';

export default function Help({ contact, version }: { contact: string | null; version: string }) {
    const { institute } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('Help')} />

            <div className="flex max-w-xl flex-col gap-8">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Help')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {t(
                            'This is where :institute keeps its map data, decides who sees it, and shows it. It runs on Geotrove, which is open source.',
                            { institute: institute?.name ?? t('your institute') },
                        )}
                    </Text>
                </div>

                <section className="flex flex-col gap-2">
                    <Heading level={2}>{t('How to use it')}</Heading>
                    <Text>
                        {rich('The :guide shows how to upload, share, publish and download data.', {
                            guide: (
                                <Link render={<a href={`${PROJECT}/blob/main/docs/guide.md`} />}>
                                    {t('user guide')}
                                </Link>
                            ),
                        })}
                    </Text>
                </section>

                {contact && (
                    <section className="flex flex-col gap-2">
                        <Heading level={2}>{t('Whom to ask')}</Heading>
                        <Text className="whitespace-pre-line wrap-anywhere">{contact}</Text>
                    </section>
                )}

                <section className="flex flex-col gap-2">
                    <Heading level={2}>{t('Your personal data')}</Heading>
                    <Text>
                        {rich('The :privacy says what is stored about you, and who sees it.', {
                            privacy: <Link href="/privacy">{t('privacy page')}</Link>,
                        })}
                    </Text>
                </section>

                <Text size="sm">
                    {t('Version :version.', { version })} <Link render={<a href={PROJECT} />}>{t('Source code')}</Link>
                </Text>
            </div>
        </AppLayout>
    );
}
