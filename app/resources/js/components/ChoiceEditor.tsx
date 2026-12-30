/** Where the author of a dashboard makes its one choice for readers: the values, and the column of each table. */

import { Button, Checkbox, Heading, Input, Select, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import type { TableLayer } from '@/lib/chart-editor';
import { answerTo } from '@/lib/chart-answer';
import { columnOf, columnsLike, MOST_VALUES, usedIn, type Choice, type Used } from '@/lib/choice';
import { t } from '@/lib/i18n';
import { newId, type Draft } from '@/lib/map-draft';
import type { Source } from '@/lib/presentation';

interface Props {
    content: Draft;
    tables: Record<string, TableLayer[]>;
    /** The datasets of the draft that the author may open. */
    sources: Source[];
    onChange: (choice: Choice | null) => void;
}

/** A column that values can be picked from. */
interface From {
    table: Used;
    column: string;
}

export default function ChoiceEditor({ content, tables, sources, onChange }: Props) {
    const { choice } = content;
    const used = usedIn(content, tables);
    const nameOf = ({ version_id, name }: Used) => {
        const title = sources.find((source) => source.version_id === version_id)?.title ?? '';

        return (tables[version_id]?.length ?? 0) > 1 ? `${title} · ${name}` : title;
    };
    const from = used.flatMap((table) => table.columns.map((column): From => ({ table, column })));
    const [picking, setPicking] = useState(false);

    return (
        <section className="flex flex-col gap-3">
            <Heading size="lg" level={2}>
                {t('Choice for readers')}
            </Heading>
            <Text>
                {t('Readers choose one value from a list, such as a country, which narrows the charts and the map.')}
            </Text>
            {choice && (
                <>
                    <Input
                        label={t('Name of the choice')}
                        maxLength={255}
                        value={choice.title}
                        onChange={(event) => onChange({ ...choice, title: event.target.value })}
                    />
                    <Text className="wrap-anywhere">{choice.values.join(', ')}</Text>
                    {choice.columns.length === 0 && (
                        <Text role="status">
                            {t('No chart or map has a column for the choice, so readers do not see it.')}
                        </Text>
                    )}
                    {used.map((table) => {
                        const column = columnOf(choice, table.version_id, table.layer);
                        const others = choice.columns.filter(
                            (one) => one.version_id !== table.version_id || one.layer !== table.layer,
                        );

                        return (
                            <Select
                                key={JSON.stringify([table.version_id, table.layer])}
                                label={t('Column of “:name” with these values', { name: nameOf(table) })}
                                // A column that the version does not have any more is shown as none.
                                value={column === undefined ? 'none' : String(table.columns.indexOf(column))}
                                onValueChange={(index) => {
                                    const picked = index === 'none' ? undefined : table.columns[Number(index)];
                                    onChange({
                                        ...choice,
                                        columns: picked
                                            ? [
                                                  ...others,
                                                  { version_id: table.version_id, layer: table.layer, column: picked },
                                              ]
                                            : others,
                                    });
                                }}
                            >
                                <Select.Option value="none">{t('None')}</Select.Option>
                                {table.columns.map((name, index) => (
                                    <Select.Option key={name} value={String(index)}>
                                        {name}
                                    </Select.Option>
                                ))}
                            </Select>
                        );
                    })}
                </>
            )}
            {picking ? (
                <Picker
                    from={from}
                    nameOf={nameOf}
                    onCancel={() => setPicking(false)}
                    onPick={({ table, column }, values) => {
                        const columns = columnsLike(used, column);
                        onChange(
                            choice
                                ? // The columns that the author chose stay.
                                  { ...choice, version_id: table.version_id, values }
                                : { id: newId(), title: column, values, version_id: table.version_id, columns },
                        );
                        setPicking(false);
                    }}
                />
            ) : from.length === 0 && !choice ? (
                <Text>{t('Add a chart or a map of data with a column of text first.')}</Text>
            ) : (
                <div className="flex flex-wrap gap-3">
                    <Button disabled={from.length === 0} onClick={() => setPicking(true)}>
                        {choice ? t('Pick other values') : t('Add a choice')}
                    </Button>
                    {choice && (
                        <Button variant="subtle" onClick={() => onChange(null)}>
                            {t('Remove the choice')}
                        </Button>
                    )}
                </div>
            )}
        </section>
    );
}

interface PickerProps {
    from: From[];
    nameOf: (table: Used) => string;
    onPick: (from: From, values: string[]) => void;
    onCancel: () => void;
}

/** Names a column whatever else is added to the dashboard or moved on it meanwhile. */
const keyOf = ({ table, column }: From) => JSON.stringify([table.version_id, table.layer, column]);

interface Found {
    values?: string[];
    failure?: string;
    more?: boolean;
}

/** The values of one column, of which the author ticks those that readers can choose. */
function Picker({ from, nameOf, onPick, onCancel }: PickerProps) {
    const [key, setKey] = useState('');
    // By column, so that a late answer for one is not shown for another.
    const [found, setFound] = useState<Record<string, Found>>({});
    const [picked, setPicked] = useState<string[]>([]);
    const source = from.find((one) => keyOf(one) === key);
    const shown = source && found[key];

    // Asked once for each column that the author looks at, as each question is counted.
    const look = async (next: string) => {
        setKey(next);
        setPicked([]);
        const chosen = from.find((one) => keyOf(one) === next);
        if (!chosen || found[next]?.values) return;
        setFound((all) => ({ ...all, [next]: {} }));
        const { table, column } = chosen;
        const asked = await answerTo(
            {
                id: '',
                version_id: table.version_id,
                question: { layer: table.layer, group_by: [column], in_order: true, limit: 500 },
            },
            undefined,
            new AbortController().signal,
        );
        const result: Found =
            'failure' in asked
                ? { failure: asked.failure }
                : {
                      values: asked.answer.groups.flatMap(({ values: [value] }) =>
                          typeof value === 'string' && value !== '' ? [value] : [],
                      ),
                      more: asked.answer.group_count > asked.answer.groups.length,
                  };
        setFound((all) => ({ ...all, [next]: result }));
    };

    return (
        <div className="flex flex-col gap-3">
            <Select
                label={t('Take the values from')}
                placeholder={t('Choose a column')}
                value={source ? key : ''}
                onValueChange={(next) => next !== '' && void look(next)}
            >
                {from.map((one) => (
                    <Select.Option key={keyOf(one)} value={keyOf(one)}>
                        {nameOf(one.table)} · {one.column}
                    </Select.Option>
                ))}
            </Select>
            {source && !shown?.values && !shown?.failure && <Text role="status">{t('Loading…')}</Text>}
            {shown?.failure && <Text role="status">{shown.failure}</Text>}
            {shown?.values && (
                <>
                    <Text size="sm">{t('Pick from 1 to :most values.', { most: MOST_VALUES })}</Text>
                    <div className="flex max-h-64 flex-col gap-2 overflow-y-auto p-1">
                        {shown.values.map((value) => (
                            <Checkbox
                                key={value}
                                label={value}
                                checked={picked.includes(value)}
                                disabled={picked.length >= MOST_VALUES && !picked.includes(value)}
                                onCheckedChange={(checked) =>
                                    setPicked((all) => (checked ? [...all, value] : all.filter((one) => one !== value)))
                                }
                            />
                        ))}
                    </div>
                    {shown.more && <Text size="sm">{t('Only the first values of this column are listed.')}</Text>}
                </>
            )}
            <div className="flex flex-wrap gap-3">
                <Button
                    variant="primary"
                    disabled={!source || picked.length === 0}
                    // In the order of the column, not in that of the ticks.
                    onClick={() =>
                        onPick(
                            source!,
                            shown!.values!.filter((value) => picked.includes(value)),
                        )
                    }
                >
                    {t('Use these values')}
                </Button>
                <Button onClick={onCancel}>{t('Cancel')}</Button>
            </div>
        </div>
    );
}
