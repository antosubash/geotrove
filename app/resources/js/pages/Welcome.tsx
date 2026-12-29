import { Button, Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import DatasetList, { type ListedDataset } from '@/components/DatasetList';
import Institute from '@/components/Institute';
import LanguageSwitch from '@/components/LanguageSwitch';
import Mark from '@/components/Mark';
import PresentationCards from '@/components/PresentationCards';
import { t } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';

interface Props {
    datasets: ListedDataset[];
    presentations: PresentationEntry[];
}

export default function Welcome({ datasets, presentations }: Props) {
    const { name, auth, registration_open } = usePage().props;

    return (
        <main className="flex min-h-dvh flex-col items-center justify-center gap-10 bg-zinc-50 px-4 py-10 dark:bg-zinc-900">
            <Head title={t('Welcome')} />

            <div className="flex flex-col items-center gap-6 text-center">
                <Mark className="size-16" />
                <Heading size="2xl" level={1} className="wrap-anywhere">
                    {name}
                </Heading>
                <Institute className="max-w-sm items-center" />
                <Text className="max-w-md">
                    {t('Keep, control and show public and private map data in one place.')}
                </Text>

                <div className="flex flex-wrap justify-center gap-2">
                    {auth.user ? (
                        <>
                            <Button href="/datasets" variant="primary">
                                {t('Go to datasets')}
                            </Button>
                            <Button href="/catalog">{t('Browse the catalog')}</Button>
                        </>
                    ) : (
                        <>
                            <Button href="/catalog" variant="primary">
                                {t('Browse the catalog')}
                            </Button>
                            <Button href="/login">{t('Log in')}</Button>
                            {registration_open && <Button href="/register">{t('Register')}</Button>}
                        </>
                    )}
                </div>
            </div>

            {presentations.length > 0 && (
                <section className="flex w-full max-w-2xl flex-col gap-4" aria-labelledby="public-presentations">
                    <Heading size="lg" level={2} id="public-presentations">
                        {t('Newest maps, stories and dashboards')}
                    </Heading>
                    <PresentationCards presentations={presentations} />
                </section>
            )}

            <section className="w-full max-w-2xl" aria-labelledby="public-datasets">
                <Heading size="lg" level={2} id="public-datasets">
                    {t('Newest public datasets')}
                </Heading>
                {datasets.length === 0 ? (
                    <Text className="mt-2">{t('There are no public datasets yet.')}</Text>
                ) : (
                    <>
                        <Text className="mt-1">{t('Anyone can open these, without an account.')}</Text>
                        <DatasetList datasets={datasets} className="mt-4" />
                    </>
                )}
            </section>

            <Link href="/privacy" variant="subtle" className="inline-block py-1 text-sm">
                {t('Privacy')}
            </Link>
            <LanguageSwitch className="max-w-40" />
        </main>
    );
}
