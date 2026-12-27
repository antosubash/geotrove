import { Badge, Button, Callout, Card, Heading, Input, Pagination, Select, Text } from '@fluxui-dev/react';
import { MagnifyingGlassIcon } from '@fluxui-dev/react/icons';
import { Form, Head, Link, router, usePage } from '@inertiajs/react';

import CatalogMap from '@/components/CatalogMap';
import AppLayout from '@/layouts/AppLayout';

interface Filters {
    q: string;
    bbox: string;
    from: string;
    to: string;
    kind: string;
}

interface Result {
    id: string;
    title: string;
    excerpt: string;
    owner: string;
    kind: 'raster' | 'vector' | 'images' | null;
    covers_from: string | null;
    covers_to: string | null;
}

interface Props {
    filters: Filters;
    results: {
        data: Result[];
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

const KINDS = { raster: 'Raster', vector: 'Vector', images: 'Photos' };

export default function Catalog({ filters, results }: Props) {
    const { auth, errors } = usePage().props;
    const filtered = Object.values(filters).some((value) => value !== '');
    const query = new URLSearchParams(Object.entries(filters).filter(([, value]) => value !== '')).toString();

    return (
        <AppLayout>
            <Head title="Catalog" />

            <div className="max-w-3xl">
                <Heading size="xl" level={1}>
                    Catalog
                </Heading>

                {Object.keys(errors).length > 0 && (
                    <Callout variant="danger" heading={Object.values(errors).join(' ')} className="mt-6" />
                )}

                {/* The key brings the fields back in line with the address after Back or "Clear filters". */}
                <Form key={JSON.stringify(filters)} action="/catalog" method="get" className="mt-6 flex flex-col gap-4">
                    <Input
                        type="search"
                        name="q"
                        aria-label="Search for words"
                        placeholder="Search datasets"
                        defaultValue={filters.q}
                        maxLength={200}
                    />
                    <div className="grid grid-cols-2 gap-4 sm:grid-cols-3">
                        <div className="col-span-2 sm:col-span-1">
                            <Select name="kind" label="Type" defaultValue={filters.kind}>
                                <Select.Option value="">Any</Select.Option>
                                <Select.Option value="raster">Raster</Select.Option>
                                <Select.Option value="vector">Vector</Select.Option>
                            </Select>
                        </div>
                        <Input type="date" name="from" label="Data from" defaultValue={filters.from} />
                        <Input type="date" name="to" label="Data to" defaultValue={filters.to} />
                    </div>
                    {filters.bbox && <input type="hidden" name="bbox" value={filters.bbox} />}
                    <div className="flex flex-wrap items-center gap-3">
                        <Button type="submit" variant="primary" icon={MagnifyingGlassIcon}>
                            Search
                        </Button>
                        {filtered && (
                            <Button href="/catalog" variant="ghost">
                                Clear filters
                            </Button>
                        )}
                        {filters.bbox && <Badge>In the chosen map area</Badge>}
                    </div>
                </Form>

                <CatalogMap key={query} query={query} onArea={(bbox) => router.get('/catalog', { ...filters, bbox })} />

                <Text className="mt-8" role="status">
                    {results.total === 1 ? '1 dataset' : `${results.total} datasets`}
                </Text>

                {results.total === 0 ? (
                    <Text className="mt-2">
                        {filtered
                            ? 'Nothing matches. Try other words or fewer filters.'
                            : auth.user?.email_verified_at
                              ? 'There are no datasets for you here yet.'
                              : auth.user
                                ? 'Confirm your email address to see your datasets.'
                                : 'Log in to see the datasets that are yours or shared with you.'}
                    </Text>
                ) : (
                    <ul className="mt-3 flex flex-col gap-3">
                        {results.data.map((dataset) => (
                            <li key={dataset.id}>
                                <Link href={`/datasets/${dataset.id}`} className="block">
                                    <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                        <Heading className="wrap-anywhere">{dataset.title}</Heading>
                                        {dataset.excerpt && (
                                            <Text className="mt-1 wrap-anywhere">{dataset.excerpt}</Text>
                                        )}
                                        <Text variant="subtle" className="mt-2 wrap-anywhere">
                                            {[
                                                dataset.kind && KINDS[dataset.kind],
                                                years(dataset.covers_from, dataset.covers_to),
                                                dataset.owner,
                                            ]
                                                .filter(Boolean)
                                                .join(' · ')}
                                        </Text>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}

                {results.last_page > 1 && (
                    <Pagination
                        className="mt-6"
                        paginator={results}
                        onPageChange={(page) => router.get('/catalog', { ...filters, page }, { preserveScroll: false })}
                    />
                )}
            </div>
        </AppLayout>
    );
}

/** "1990–1999", "from 2010", "until 1980" or nothing. */
function years(from: string | null, to: string | null): string | null {
    const [first, last] = [from?.slice(0, 4), to?.slice(0, 4)];
    if (first && last) {
        return first === last ? first : `${first}–${last}`;
    }

    return first ? `from ${first}` : last ? `until ${last}` : null;
}
