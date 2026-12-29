import { Badge, Button, Callout, Heading, Input, Select, Text } from '@fluxui-dev/react';
import { AdjustmentsHorizontalIcon, MagnifyingGlassIcon, MapIcon } from '@fluxui-dev/react/icons';
import { Form, Head, router, usePage } from '@inertiajs/react';
import { useMemo, useState } from 'react';

import CatalogMap from '@/components/CatalogMap';
import CatalogQuestion from '@/components/CatalogQuestion';
import DatasetList, { type ListedDataset } from '@/components/DatasetList';
import Pagination from '@/components/Pagination';
import AppLayout from '@/layouts/AppLayout';
import type { Provider } from '@/lib/asking';
import { t, tc } from '@/lib/i18n';
import { useWide } from '@/lib/use-wide';
import { licenceName } from '@/lib/licence';

interface Filters {
    q: string;
    bbox: string;
    from: string;
    to: string;
    kind: string;
    keyword: string;
    licence: string;
    sort: string;
}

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
    // On a phone the filters and the map would push every result off the first screen, so they open on request.
    const wide = useWide();
    const narrowing = [filters.kind, filters.licence, filters.keyword, filters.from, filters.to].filter(
        (value) => value !== '',
    ).length;
    // A licence from the address that no dataset here has still has to be in sight.
    const offered = filters.licence && !licences.includes(filters.licence) ? [filters.licence, ...licences] : licences;
    // What the order select shows, so that it does not jump back while the new order loads.
    const [order, setOrder] = useState({ sent: sort, chosen: sort });
    if (order.sent !== sort) {
        setOrder({ sent: sort, chosen: sort });
    }
    const [asked, setAsked] = useState(false);
    const [mapAsked, setMapAsked] = useState(false);
    const withMap = wide || mapAsked || filters.bbox !== '';
    // What the mouse and the focus are on, and what was chosen on this map. Another search starts a new map.
    // The mouse may rest on one card while the keyboard moves to another, so each is kept by itself.
    const [pointed, setPointed] = useState<{ mouse: string | null; focus: string | null }>({
        mouse: null,
        focus: null,
    });
    const [chosenOnMap, setChosenOnMap] = useState({ query, ids: [] as string[] });
    // Without the map, what was chosen on it is not marked either.
    const picked = withMap && chosenOnMap.query === query ? chosenOnMap.ids : undefined;
    const marked = useMemo(
        () => [...(picked ?? []), pointed.mouse, pointed.focus].filter((id) => id !== null),
        [picked, pointed],
    );
    const pick = (found: { id: string }[]) => {
        setChosenOnMap({ query, ids: found.map((dataset) => dataset.id) });
        // Of several, the list under the map lets the person choose, so the page stays where it is.
        if (found.length === 1) {
            const card = document.querySelector<HTMLElement>(`[data-dataset="${CSS.escape(found[0]!.id)}"]`);
            card?.focus({ preventScroll: true });
            card?.scrollIntoView({ block: 'nearest' });
        }
    };
    // A refused filter has to be in sight.
    const withFilters = asked || Object.keys(errors).length > 0;

    return (
        <AppLayout>
            <Head title={t('Catalog')} />

            <div className="max-w-3xl">
                <Heading size="xl" level={1}>
                    {t('Catalog')}
                </Heading>

                {Object.keys(errors).length > 0 && (
                    <Callout variant="danger" heading={Object.values(errors).join(' ')} className="mt-6" />
                )}

                {/* What it sets is in the fields below. */}
                {question && <CatalogQuestion asked={question} onAnswer={() => setAsked(true)} />}

                {/* The key brings the fields back in line with the address after Back or "Clear filters". */}
                <Form
                    key={JSON.stringify(narrowed)}
                    action="/catalog"
                    method="get"
                    className="mt-6 flex flex-col gap-4"
                >
                    <Input
                        type="search"
                        name="q"
                        aria-label={t('Search for words')}
                        placeholder={t('Search datasets')}
                        defaultValue={filters.q}
                        maxLength={200}
                    />
                    <div
                        id="catalog-filters"
                        className={`grid grid-cols-2 gap-4 sm:grid-cols-3 ${withFilters ? '' : 'max-sm:hidden'}`}
                    >
                        <div className="col-span-2 sm:col-span-1">
                            <Select name="kind" label={t('Type')} defaultValue={filters.kind}>
                                <Select.Option value="">{t('Any')}</Select.Option>
                                <Select.Option value="raster">{t('Raster')}</Select.Option>
                                <Select.Option value="vector">{t('Vector')}</Select.Option>
                                <Select.Option value="images">{t('Photos')}</Select.Option>
                            </Select>
                        </div>
                        <div className="col-span-2 sm:col-span-1">
                            <Select name="licence" label={t('Licence')} defaultValue={filters.licence}>
                                <Select.Option value="">{t('Any')}</Select.Option>
                                {offered.map((licence) => (
                                    <Select.Option key={licence} value={licence}>
                                        {licenceName(licence)}
                                    </Select.Option>
                                ))}
                            </Select>
                        </div>
                        <div className="col-span-2 sm:col-span-1">
                            <Input
                                name="keyword"
                                label={t('Keyword')}
                                list="catalog-keywords"
                                defaultValue={filters.keyword}
                                maxLength={255}
                                autoComplete="off"
                            />
                            <datalist id="catalog-keywords">
                                {keywords.map((keyword) => (
                                    <option key={keyword} value={keyword} />
                                ))}
                            </datalist>
                        </div>
                        <Input type="date" name="from" label={t('Data from')} defaultValue={filters.from} />
                        <Input type="date" name="to" label={t('Data to')} defaultValue={filters.to} />
                    </div>
                    {filters.bbox && <input type="hidden" name="bbox" value={filters.bbox} />}
                    {sort && <input type="hidden" name="sort" value={sort} />}
                    <div className="flex flex-wrap items-center gap-3">
                        <Button type="submit" variant="primary" icon={MagnifyingGlassIcon}>
                            {t('Search')}
                        </Button>
                        <Button
                            className="sm:hidden"
                            icon={AdjustmentsHorizontalIcon}
                            aria-expanded={withFilters}
                            aria-controls="catalog-filters"
                            onClick={() => setAsked(!asked)}
                        >
                            {narrowing > 0 ? t('Filters (:count)', { count: narrowing }) : t('Filters')}
                        </Button>
                        {filtered && (
                            <Button href="/catalog" variant="ghost">
                                {t('Clear filters')}
                            </Button>
                        )}
                        {filters.bbox && (
                            <>
                                <Badge>{t('In the chosen map area')}</Badge>
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => router.get('/catalog', { ...filters, bbox: '' })}
                                >
                                    {t('Search everywhere')}
                                </Button>
                            </>
                        )}
                    </div>
                </Form>

                {/* A map that is not shown is not made: it could not measure itself, and would load for nothing. */}
                {withMap ? (
                    <CatalogMap
                        key={query}
                        query={query}
                        highlighted={marked}
                        onPick={pick}
                        onArea={(bbox) => router.get('/catalog', { ...filters, bbox })}
                    />
                ) : (
                    <Button className="mt-4" icon={MapIcon} onClick={() => setMapAsked(true)}>
                        {t('Show map')}
                    </Button>
                )}

                <div className="mt-8 flex flex-wrap items-center justify-between gap-3">
                    <Text role="status">{tc(results.total, ':count dataset', ':count datasets')}</Text>
                    <div className="w-44">
                        <Select
                            aria-label={t('Order')}
                            // Without words the newest come first anyway.
                            value={!filters.q && order.chosen === 'newest' ? '' : order.chosen}
                            onValueChange={(chosen) => {
                                setOrder({ sent: sort, chosen });
                                // The arrow keys choose while the list is closed, so the page stays as it is.
                                router.get(
                                    '/catalog',
                                    { ...filters, sort: chosen },
                                    { preserveState: true, preserveScroll: true },
                                );
                            }}
                        >
                            <Select.Option value="">{filters.q ? t('Best match') : t('Newest first')}</Select.Option>
                            {filters.q && <Select.Option value="newest">{t('Newest first')}</Select.Option>}
                            <Select.Option value="oldest">{t('Oldest first')}</Select.Option>
                            <Select.Option value="title">{t('Title A to Z')}</Select.Option>
                        </Select>
                    </div>
                </div>

                {filters.bbox && (
                    <Text className="mt-2">
                        {t('Datasets that you have to ask for are left out here, because their place is not shown.')}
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
                        onPageChange={(page) => router.get('/catalog', { ...filters, page }, { preserveScroll: false })}
                    />
                )}
            </div>
        </AppLayout>
    );
}
