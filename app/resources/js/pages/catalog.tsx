import { Button, Callout, Heading, Input, Select, Text } from '@fluxui-dev/react';
import { MagnifyingGlassIcon } from '@fluxui-dev/react/icons';
import type { VisitOptions } from '@inertiajs/core';
import { Head, router, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState } from 'react';

import CatalogFilters, { type Filters } from '@/components/CatalogFilters';
import CatalogMap from '@/components/CatalogMap';
import DatasetList, { type ListedDataset } from '@/components/DatasetList';
import Pagination from '@/components/Pagination';
import AppLayout, { MenuButton } from '@/layouts/AppLayout';
import type { Provider } from '@/lib/asking';
import { isBesideMap } from '@/lib/beside-map';
import { t, tc } from '@/lib/i18n';

interface Props {
    filters: Filters;
    /// Who gets a question. Nothing for guests, and while no provider is set.
    question: Provider | null;
    /// Of the datasets that the person may find.
    licences: string[];
    keywords: string[];
    results: {
        data: ListedDataset[];
        current_page: number;
        last_page: number;
        per_page: number;
        total: number;
        from: number | null;
        to: number | null;
        prev_page_url: string | null;
        next_page_url: string | null;
    };
}

export default function Catalog({ filters, question, licences, keywords, results }: Props) {
    const { auth, errors } = usePage().props;
    // The order narrows nothing.
    const { sort, ...narrowed } = filters;
    const filtered = Object.values(narrowed).some((value) => value !== '');
    const query = new URLSearchParams(Object.entries(narrowed).filter(([, value]) => value !== '')).toString();
    const words = useRef<HTMLInputElement>(null);
    // After Back or an answered question the field follows the address, and keeps the focus if it has it.
    useEffect(() => {
        if (words.current) words.current.value = filters.q;
    }, [filters.q]);
    // Words that were typed but not sent yet count too. The map stays as it is while nothing else is searched for.
    const go = (changed: Partial<Filters> & { page?: number }, options: VisitOptions = {}) =>
        router.get(
            '/catalog',
            { ...filters, q: words.current?.value ?? filters.q, ...changed },
            { preserveState: true, preserveScroll: true, ...options },
        );
    // What the order select shows, so that it does not jump back while the new order loads.
    const [order, setOrder] = useState({ sent: sort, chosen: sort });
    if (order.sent !== sort) {
        setOrder({ sent: sort, chosen: sort });
    }
    // What the mouse and the focus are on, and what was chosen on this map. Another search starts a new map.
    // The mouse may rest on one card while the keyboard moves to another, so each is kept by itself.
    const [pointed, setPointed] = useState<{ mouse: string | null; focus: string | null }>({
        mouse: null,
        focus: null,
    });
    const [chosenOnMap, setChosenOnMap] = useState({ query, ids: [] as string[] });
    const picked = chosenOnMap.query === query ? chosenOnMap.ids : undefined;
    const marked = useMemo(
        () => [...(picked ?? []), pointed.mouse, pointed.focus].filter((id) => id !== null),
        [picked, pointed],
    );
    const pick = (found: { id: string }[]) => {
        setChosenOnMap({ query, ids: found.map((dataset) => dataset.id) });
        // On a phone the list would come up over the map that was just touched.
        if (found.length === 1 && isBesideMap()) {
            document
                .querySelector(`[data-dataset="${CSS.escape(found[0]!.id)}"]`)
                ?.scrollIntoView({ block: 'nearest' });
        }
    };

    return (
        <AppLayout
            map={
                <CatalogMap
                    key={query}
                    query={query}
                    highlighted={marked}
                    onPick={pick}
                    onArea={(bbox) => go({ bbox })}
                />
            }
            top={
                <div className="flex flex-col gap-2 lg:gap-3">
                    <Heading size="xl" level={1} className="max-lg:sr-only">
                        {t('Catalog')}
                    </Heading>
                    <div className="flex gap-2">
                        <MenuButton />
                        <form
                            role="search"
                            className="grow rounded-lg max-lg:bg-white max-lg:shadow-md dark:max-lg:bg-zinc-700"
                            onSubmit={(event) => {
                                event.preventDefault();
                                go({});
                            }}
                        >
                            <Input
                                ref={words}
                                type="search"
                                name="q"
                                icon={MagnifyingGlassIcon}
                                aria-label={t('Search for words')}
                                placeholder={t('Search datasets')}
                                defaultValue={filters.q}
                                maxLength={200}
                                enterKeyHint="search"
                            />
                        </form>
                    </div>
                    <CatalogFilters
                        filters={filters}
                        question={question}
                        licences={licences}
                        keywords={keywords}
                        onChange={go}
                    />
                </div>
            }
        >
            <Head title={t('Catalog')} />

            {Object.keys(errors).length > 0 && (
                <Callout variant="danger" heading={Object.values(errors).join(' ')} className="mb-4" />
            )}

            <div className="flex flex-wrap items-center justify-between gap-3">
                <Text role="status">{tc(results.total, ':count dataset', ':count datasets')}</Text>
                <div className="w-44">
                    <Select
                        aria-label={t('Order')}
                        // Without words the newest come first anyway.
                        value={!filters.q && order.chosen === 'newest' ? '' : order.chosen}
                        onValueChange={(chosen) => {
                            setOrder({ sent: sort, chosen });
                            go({ q: filters.q, sort: chosen });
                        }}
                    >
                        <Select.Option value="">{filters.q ? t('Best match') : t('Newest first')}</Select.Option>
                        {filters.q && <Select.Option value="newest">{t('Newest first')}</Select.Option>}
                        <Select.Option value="oldest">{t('Oldest first')}</Select.Option>
                        <Select.Option value="title">{t('Title A to Z')}</Select.Option>
                    </Select>
                </div>
            </div>

            {filtered && (
                <div className="mt-2 flex flex-wrap items-center gap-2">
                    <Button href="/catalog" size="sm">
                        {t('Clear filters')}
                    </Button>
                    {filters.bbox && (
                        <Button size="sm" onClick={() => go({ bbox: '' })}>
                            {t('Search everywhere')}
                        </Button>
                    )}
                </div>
            )}

            {filters.bbox && (
                <Text className="mt-2">
                    {t('In the chosen map area')}
                    {'. '}
                    {t(
                        'Tables are left out here, and so are datasets that you have to ask for, because no place of theirs is shown.',
                    )}
                </Text>
            )}

            {results.total === 0 ? (
                <Text className="mt-2">
                    {filtered
                        ? t('Nothing matches. Try other words or fewer filters.')
                        : auth.user?.email_verified_at
                          ? t('There are no datasets for you here yet.')
                          : auth.user
                            ? t('Confirm your email address to see your datasets.')
                            : t('Log in to see the datasets that are yours or shared with you.')}
                </Text>
            ) : (
                <DatasetList
                    datasets={results.data}
                    className="mt-3"
                    marked={marked}
                    onPoint={(by, id) => setPointed((now) => ({ ...now, [by]: id }))}
                />
            )}

            {results.last_page > 1 && (
                <Pagination
                    className="mt-6"
                    current={results.current_page}
                    last={results.last_page}
                    onPageChange={(page) => go({ q: filters.q, page }, { preserveScroll: false })}
                />
            )}
        </AppLayout>
    );
}
