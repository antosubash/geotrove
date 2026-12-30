import { Button, Heading, Select, Table, Text } from '@/components/ui';
import { Head, router } from '@inertiajs/react';

import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import AppLayout from '@/layouts/AppLayout';
import { formats, msg, t, tc } from '@/lib/i18n';

type Value = string | number | boolean | null;

interface Props {
    dataset: { id: string; title: string };
    version_id: string;
    /** The names of the layers. */
    layers: string[];
    /** The layers are the sheets of a spreadsheet. */
    sheets: boolean;
    /** Counted from 1. */
    layer: number;
    /** How many rows and columns come before the ones shown. */
    skip: number;
    skip_columns: number;
    table: {
        fitting: number;
        column_count: number;
        columns: { name: string; type: string }[];
        rows: Value[][];
    };
}

const ROWS = 50;
const COLUMNS = 20;

export default function Rows({ dataset, version_id, layers, sheets, layer, skip, skip_columns, table }: Props) {
    const at = (place: { layer?: number; skip?: number; skip_columns?: number }) =>
        `/versions/${version_id}/rows?${new URLSearchParams(
            Object.entries({ layer, skip, skip_columns, ...place }).map(([name, value]) => [name, String(value)]),
        ).toString()}`;
    const isEmpty = table.rows.length === 0 || table.columns.length === 0;

    return (
        <AppLayout>
            <Head title={t('Table of :title', { title: dataset.title })} />

            <div className="flex flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Table')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
                </div>

                {layers.length > 1 && (
                    <div className="w-full max-w-sm">
                        <Select
                            label={sheets ? t('Sheet') : t('Layer')}
                            value={String(layer)}
                            onChange={(event) =>
                                router.get(
                                    at({ layer: Number(event.target.value), skip: 0, skip_columns: 0 }),
                                    {},
                                    { preserveState: true },
                                )
                            }
                        >
                            {layers.map((name, index) => (
                                <Select.Option key={index} value={String(index + 1)}>
                                    {name}
                                </Select.Option>
                            ))}
                        </Select>
                    </div>
                )}

                {isEmpty ? (
                    <Text>
                        {table.fitting === 0 || table.column_count === 0
                            ? t('This table has nothing to show.')
                            : t('The table ends before this place.')}
                    </Text>
                ) : (
                    // Other columns start at the left again.
                    <Table ref={scrollsByKeyboard} key={`${layer}-${skip_columns}`}>
                        <Table.Columns>
                            {table.columns.map((column, index) => (
                                <Table.Column key={index} align={isNumber(column.type) ? 'end' : 'start'}>
                                    {column.name}
                                </Table.Column>
                            ))}
                        </Table.Columns>
                        <Table.Rows>
                            {table.rows.map((row, index) => (
                                <Table.Row key={skip + index}>
                                    {row.map((value, column) => (
                                        <Table.Cell
                                            key={column}
                                            align={isNumber(table.columns[column].type) ? 'end' : 'start'}
                                            className="whitespace-normal"
                                        >
                                            {/* A long text gets a few lines, a short one none. */}
                                            <div
                                                className={`w-max max-w-64 wrap-anywhere ${isNumber(table.columns[column].type) ? 'ml-auto' : ''}`}
                                            >
                                                {shown(value)}
                                            </div>
                                        </Table.Cell>
                                    ))}
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                )}

                <Pages
                    what="rows"
                    first={skip}
                    shown={table.rows.length}
                    all={table.fitting}
                    step={ROWS}
                    to={(skip) => at({ skip })}
                />
                {table.column_count > COLUMNS && (
                    <Pages
                        what="columns"
                        first={skip_columns}
                        shown={table.columns.length}
                        all={table.column_count}
                        step={COLUMNS}
                        to={(skip_columns) => at({ skip_columns })}
                    />
                )}

                <Button href={`/datasets/${dataset.id}`} variant="ghost" className="self-start">
                    {t('Back to the dataset')}
                </Button>
            </div>
        </AppLayout>
    );
}

interface PagesProps {
    what: keyof typeof PAGES;
    first: number;
    shown: number;
    all: number;
    step: number;
    to: (first: number) => string;
}

const PAGES = {
    rows: {
        label: msg('Rows'),
        range: msg('Rows :first to :last of :all'),
        previous: msg('Previous rows'),
        next: msg('Next rows'),
    },
    columns: {
        label: msg('Columns'),
        range: msg('Columns :first to :last of :all'),
        previous: msg('Previous columns'),
        next: msg('Next columns'),
    },
};

/** Says which part is shown, and leads to the parts beside it. */
function Pages({ what, first, shown, all, step, to }: PagesProps) {
    const before = Math.max(0, Math.min(first, all) - step);
    const after = first + step;
    const words = PAGES[what];
    const range = { first: format(first + 1), last: format(first + shown), all: format(all) };
    const count = what === 'rows' ? tc(all, ':count row', ':count rows') : tc(all, ':count column', ':count columns');

    return (
        <nav aria-label={t(words.label)} className="flex flex-wrap items-center gap-3">
            <Text role="status">{shown > 0 ? t(words.range, range) : count}</Text>
            {first > 0 && all > 0 && (
                <Button href={to(before)} preserveState>
                    {t(words.previous)}
                </Button>
            )}
            {after < all && (
                <Button href={to(after)} preserveState>
                    {t(words.next)}
                </Button>
            )}
        </nav>
    );
}

function format(count: number): string {
    return count.toLocaleString(formats());
}

function isNumber(type: string): boolean {
    return type === 'integer' || type === 'number';
}

/** Numbers stay as they are in the file, because a separator could be mistaken for a decimal point. */
function shown(value: Value): string {
    return value === null ? '–' : String(value);
}
