import { Badge, Button, Card, Heading, Input, Radio, Text } from '@fluxui-dev/react';
import { MagnifyingGlassIcon, PlusIcon } from '@fluxui-dev/react/icons';
import { Head, Link, usePage, useRemember } from '@inertiajs/react';

import Status from '@/components/Status';
import StorageUse, { type Storage } from '@/components/StorageUse';
import AppLayout from '@/layouts/AppLayout';
import { msg, t, tc } from '@/lib/i18n';

/** What is wrong or still going on with a dataset's file, in the words and colour of its badge. */
const STATES = {
    importing: [msg('Importing'), 'blue'],
    uploading: [msg('Upload not finished'), 'amber'],
    converting: [msg('Converting'), 'blue'],
    failed: [msg('Conversion failed'), 'red'],
    withdrawn: [msg('Withdrawn'), 'amber'],
} as const;

/** A phone shows about five at a time, so a long list comes in parts. */
const PART = 20;

interface Listed {
    id: string;
    title: string;
    owner: string;
    is_owner: boolean;
    state: keyof typeof STATES | null;
}

interface Props {
    /** The person's own, and those shared with them. */
    datasets: Listed[];
    /** Those the person marked and may still see. */
    favourites: Listed[];
    storage: Storage;
}

export default function Index({ datasets, favourites, storage }: Props) {
    const { status } = usePage().props;
    // Kept, so that Back from a dataset returns to what was searched for.
    const [words, setWords] = useRemember('', 'datasets-words');
    const [count, setCount] = useRemember(PART, 'datasets-count');

    const [list, setList] = useRemember('all', 'datasets-list');
    // Once the last mark is gone there is nothing to choose.
    const onlyFavourites = list === 'favourites' && favourites.length > 0;
    const shown = onlyFavourites ? favourites : datasets;

    const wanted = words.trim().toLocaleLowerCase();
    const found = shown.filter((dataset) => dataset.title.toLocaleLowerCase().includes(wanted));

    return (
        <AppLayout>
            <Head title={t('Datasets')} />

            <div className="max-w-3xl">
                <Status message={status} className="mb-6" />

                <div className="flex flex-wrap items-center justify-between gap-4">
                    <Heading size="xl" level={1}>
                        {t('Datasets')}
                    </Heading>
                    <Button href="/datasets/create" variant="primary" icon={PlusIcon}>
                        {t('New dataset')}
                    </Button>
                </div>

                <Text className="mt-2">
                    <StorageUse storage={storage} />
                </Text>

                {favourites.length > 0 && (
                    <Radio.Group
                        variant="segmented"
                        aria-label={t('Which datasets')}
                        value={onlyFavourites ? 'favourites' : 'all'}
                        onValueChange={(value) => {
                            setList(value as string);
                            setCount(PART);
                        }}
                        className="mt-6"
                    >
                        <Radio value="all" label={t('All')} />
                        <Radio value="favourites" label={t('Favourites')} />
                    </Radio.Group>
                )}

                {datasets.length === 0 && favourites.length === 0 ? (
                    <Text className="mt-4">
                        {t('There are no datasets yet. Create one, or ask a colleague to share theirs with you.')}
                    </Text>
                ) : (
                    <>
                        <Input
                            type="search"
                            icon={MagnifyingGlassIcon}
                            aria-label={t('Search your datasets')}
                            placeholder={t('Search by title')}
                            value={words}
                            onChange={(event) => {
                                setWords(event.target.value);
                                setCount(PART);
                            }}
                            className="mt-6"
                        />
                        {/* Only favourites of other people's datasets: the person's own list is empty. */}
                        {shown.length === 0 && (
                            <Text className="mt-3">
                                {t(
                                    'There are no datasets yet. Create one, or ask a colleague to share theirs with you.',
                                )}
                            </Text>
                        )}
                        {wanted !== '' && (
                            <Text className="mt-3" role="status">
                                {found.length === 0
                                    ? t('No title matches.')
                                    : tc(found.length, ':count found', ':count found')}
                            </Text>
                        )}
                        <ul className="mt-3 flex flex-col gap-3">
                            {found.slice(0, count).map((dataset) => (
                                <li key={dataset.id}>
                                    <Link href={`/datasets/${dataset.id}`} className="block">
                                        <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                            <Heading className="wrap-anywhere">{dataset.title}</Heading>
                                            <Text className="wrap-anywhere">
                                                {dataset.is_owner
                                                    ? t('Yours')
                                                    : onlyFavourites
                                                      ? t('By :name', { name: dataset.owner })
                                                      : t('Shared with you by :name', { name: dataset.owner })}
                                            </Text>
                                            {dataset.state && (
                                                <Badge size="sm" color={STATES[dataset.state][1]} className="mt-2">
                                                    {t(STATES[dataset.state][0])}
                                                </Badge>
                                            )}
                                        </Card>
                                    </Link>
                                </li>
                            ))}
                        </ul>
                        {found.length > count && (
                            <Button className="mt-4" onClick={() => setCount(count + PART)}>
                                {t('Show more')}
                            </Button>
                        )}
                    </>
                )}
            </div>
        </AppLayout>
    );
}
