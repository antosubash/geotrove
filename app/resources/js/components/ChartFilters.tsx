import { Button, Input, Select, Text, Textarea } from '@fluxui-dev/react';
import { useRef, useState } from 'react';

import ColumnSelect from '@/components/ColumnSelect';
import { questionKey } from '@/lib/chart';
import type { Column, ColumnType } from '@/lib/chart-editor';
import {
    MOST_FILTERS,
    MOST_VALUES,
    filterOf,
    needsValue,
    rowOf,
    testName,
    testsOf,
    withTest,
    type Filter,
    type Row,
    type Test,
} from '@/lib/chart-filters';
import { t } from '@/lib/i18n';

interface Held {
    key: number;
    row: Row;
    /** As it was stored, which stays until the author changes the row. */
    stored?: Filter;
}

interface Props {
    filters: Filter[];
    columns: Column[];
    /** Only the conditions that are complete, as the chart would be saved with a half-typed one otherwise. */
    onChange: (filters: Filter[]) => void;
}

/** Chooses which rows a chart counts. */
export default function ChartFilters({ filters, columns, onChange }: Props) {
    const [held, setHeld] = useState<Held[]>(() => filters.map((stored, key) => ({ key, row: rowOf(stored), stored })));
    const next = useRef(filters.length);
    const typeOf = (column: string) => columns.find(({ name }) => name === column)?.type;
    const made = ({ row, stored }: Held) => {
        if (stored) return stored;
        const type = typeOf(row.column);

        return type ? filterOf(row, type) : null;
    };
    const set = (rows: Held[]) => {
        setHeld(rows);
        const complete = rows.map(made).filter((filter) => filter !== null);
        // A save that changes nothing would still end a review that the draft waits for.
        if (questionKey({ filters: complete }) !== questionKey({ filters })) onChange(complete);
    };
    const change = (key: number, row: Row) => set(held.map((one) => (one.key === key ? { key, row } : one)));
    const [first] = columns;

    return (
        <fieldset className="flex min-w-0 flex-col gap-3">
            <legend className="text-sm font-medium text-zinc-800 dark:text-white">{t('Only some rows')}</legend>
            {held.length > 1 && <Text size="sm">{t('A row is counted if it fits all of these.')}</Text>}
            {held.map((one, index) => (
                <Condition
                    key={one.key}
                    number={index + 1}
                    row={one.row}
                    type={typeOf(one.row.column)}
                    columns={columns}
                    isMissing={made(one) === null}
                    onChange={(row) => change(one.key, row)}
                    onRemove={() => set(held.filter(({ key }) => key !== one.key))}
                />
            ))}
            {first && held.length < MOST_FILTERS && (
                <Button
                    size="sm"
                    className="self-start"
                    onClick={() =>
                        set([
                            ...held,
                            { key: next.current++, row: { column: first.name, is: 'equal', text: start(first.type) } },
                        ])
                    }
                >
                    {t('Add a condition')}
                </Button>
            )}
        </fieldset>
    );
}

/** A yes or no has a value from the start, as its list always shows one. */
const start = (type: ColumnType) => (type === 'boolean' ? 'true' : '');

function Condition({
    number,
    row,
    type,
    columns,
    isMissing,
    onChange,
    onRemove,
}: {
    number: number;
    row: Row;
    /** `undefined` if the file does not have the column any more. */
    type: ColumnType | undefined;
    columns: Column[];
    isMissing: boolean;
    onChange: (row: Row) => void;
    onRemove: () => void;
}) {
    const value = { label: t('Value'), value: row.text };
    const typed = (text: string) => onChange({ ...row, text });

    return (
        <div
            role="group"
            aria-label={t('Condition :number', { number })}
            className="flex min-w-0 flex-col gap-2 border-s-2 border-zinc-200 ps-3 dark:border-white/10"
        >
            <div className="grid grid-cols-1 items-start gap-2 sm:grid-cols-3">
                <ColumnSelect
                    label={t('Column')}
                    columns={columns}
                    value={row.column}
                    onChange={(column) =>
                        column.name !== row.column &&
                        onChange({ column: column.name, is: 'equal', text: start(column.type) })
                    }
                />
                {type && (
                    <Select
                        label={t('Condition')}
                        value={row.is}
                        onValueChange={(is) => onChange(withTest(row, is as Test))}
                    >
                        {/* One that the API saved can be more than this list offers. */}
                        {[...new Set([...testsOf(type), row.is])].map((is) => (
                            <Select.Option key={is} value={is}>
                                {testName(is, type)}
                            </Select.Option>
                        ))}
                    </Select>
                )}
                {!type || !needsValue(row.is) ? null : type === 'boolean' ? (
                    <Select label={t('Value')} value={row.text} onValueChange={typed}>
                        <Select.Option value="true">{t('yes')}</Select.Option>
                        <Select.Option value="false">{t('no')}</Select.Option>
                    </Select>
                ) : row.is === 'one_of' ? (
                    <Textarea
                        {...value}
                        rows={3}
                        description={t('One value on each line, at most :count.', { count: MOST_VALUES })}
                        onChange={(event) => typed(event.target.value)}
                    />
                ) : type === 'date' ? (
                    <Input {...value} type="date" onChange={(event) => typed(event.target.value)} />
                ) : type === 'time' ? (
                    <Input
                        {...value}
                        type="datetime-local"
                        step={1}
                        // The field has no zone. It is said below.
                        value={row.text.replace(/Z$/, '')}
                        description={t('In UTC.')}
                        onChange={(event) => typed(event.target.value)}
                    />
                ) : (
                    <Input
                        {...value}
                        type={type === 'text' ? 'text' : 'number'}
                        step="any"
                        onChange={(event) => typed(event.target.value)}
                    />
                )}
            </div>
            {isMissing && (
                <Text size="sm">{t('This condition does not count until it has a value that fits the column.')}</Text>
            )}
            <Button size="sm" variant="ghost" className="self-start" onClick={onRemove}>
                {t('Remove condition :number', { number })}
            </Button>
        </div>
    );
}
