import { Button, Heading, Input, Link, Text } from '@/components/ui';
import { MagnifyingGlassIcon } from '@heroicons/react/16/solid';
import { Head, router, usePage } from '@inertiajs/react';

import { DatasetTiles, type ListedDataset } from '@/components/DatasetList';
import Institute from '@/components/Institute';
import LanguageSwitch from '@/components/LanguageSwitch';
import Mark from '@/components/Mark';
import PresentationCards from '@/components/PresentationCards';
import { t } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';
import terrain from '../../images/terrain.webp';

/** Its licence asks for these words, so they are not translated. */
const TERRAIN_SOURCE =
    'Produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved. The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-90.';

interface Props {
    datasets: ListedDataset[];
    presentations: PresentationEntry[];
}

export default function Welcome({ datasets, presentations }: Props) {
    const { name, auth, registration_open } = usePage().props;

    return (
        <main className="relative isolate min-h-dvh bg-zinc-100 lg:p-8 dark:bg-zinc-900">
            <Head title={t('Welcome')} />
            {/* Decoration. On a phone the page scrolls up over it, as over a map. */}
            <img
                src={terrain}
                alt=""
                width={1408}
                height={1218}
                className="sticky top-0 -z-10 -mb-[max(38svh,14rem)] h-[max(38svh,14rem)] w-full object-cover lg:fixed lg:inset-0 lg:mb-0 lg:h-dvh dark:brightness-75"
            />

            {/* As high as the picture, or higher if a long name needs it: then the page starts further down. */}
            <div className="flex min-h-[max(38svh,14rem)] items-start justify-between gap-3 p-3 pb-9 lg:min-h-0 lg:p-0">
                <div className="flex min-w-0 flex-col gap-2 rounded-xl bg-white px-4 py-3 shadow-md dark:bg-zinc-800">
                    <span className="flex items-center gap-2.5 font-brand text-lg font-bold wrap-anywhere text-zinc-800 dark:text-white">
                        <Mark className="size-6 shrink-0" />
                        {name}
                    </span>
                    <Institute className="max-w-52" />
                </div>
                <div className="flex flex-wrap justify-end gap-2">
                    {auth.user ? (
                        <Button href="/datasets" className="h-11 shadow-md">
                            {t('Go to datasets')}
                        </Button>
                    ) : (
                        <>
                            <Button href="/login" className="h-11 shadow-md">
                                {t('Log in')}
                            </Button>
                            {registration_open && (
                                <Button href="/register" className="h-11 shadow-md">
                                    {t('Register')}
                                </Button>
                            )}
                        </>
                    )}
                </div>
            </div>

            <div className="relative -mt-6 flex min-h-[calc(62svh+1.5rem)] flex-col gap-8 rounded-t-2xl bg-white p-5 pt-7 shadow-[0_-4px_16px_rgb(0_0_0/0.12)] sm:p-8 lg:mt-8 lg:min-h-0 lg:max-w-xl lg:rounded-2xl lg:shadow-lg dark:bg-zinc-800">
                <div className="flex flex-col gap-5">
                    <Heading size="2xl" level={1} className="text-balance">
                        {t('Public and private map data in one place')}
                    </Heading>
                    <form
                        role="search"
                        className="flex gap-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            const q = new FormData(event.currentTarget).get('q');
                            router.get('/catalog', q ? { q } : {});
                        }}
                    >
                        <div className="grow">
                            <Input
                                type="search"
                                name="q"
                                icon={MagnifyingGlassIcon}
                                aria-label={t('Search for words')}
                                placeholder={t('Search datasets')}
                                maxLength={200}
                                enterKeyHint="search"
                            />
                        </div>
                        <Button type="submit" variant="primary">
                            {t('Search')}
                        </Button>
                    </form>
                </div>

                <section className="flex flex-col gap-4" aria-labelledby="public-datasets">
                    <div className="flex items-baseline justify-between gap-4">
                        <Heading size="lg" level={2} id="public-datasets">
                            {t('Newest public datasets')}
                        </Heading>
                        <Link href="/catalog" className="shrink-0 py-1 text-sm">
                            {t('See all')}
                        </Link>
                    </div>
                    {datasets.length === 0 ? (
                        <Text>{t('There are no public datasets yet.')}</Text>
                    ) : (
                        <DatasetTiles datasets={datasets} />
                    )}
                </section>

                {presentations.length > 0 && (
                    <section className="flex flex-col gap-4" aria-labelledby="public-presentations">
                        <Heading size="lg" level={2} id="public-presentations">
                            {t('Newest maps, stories and dashboards')}
                        </Heading>
                        <PresentationCards presentations={presentations} />
                    </section>
                )}

                <footer className="mt-auto flex flex-col gap-4">
                    <div className="flex flex-wrap items-center justify-between gap-4">
                        <Link href="/privacy" variant="subtle" className="inline-block py-1 text-sm">
                            {t('Privacy')}
                        </Link>
                        <LanguageSwitch className="max-w-40" />
                    </div>
                    <Text className="text-xs">
                        {t('Picture:')} <span lang="en">{TERRAIN_SOURCE}</span>
                    </Text>
                </footer>
            </div>
        </main>
    );
}
