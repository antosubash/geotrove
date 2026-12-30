import { Button, Input, Radio, Select, Text } from '@/components/ui';
import { useState } from 'react';

import Chart from '@/components/Chart';
import ChartFilters from '@/components/ChartFilters';
import ColumnSelect from '@/components/ColumnSelect';
import {
    groupingOf,
    measures,
    questionKey,
    type Calculation,
    type ChartKind,
    type ChartPart,
    type Question,
    type Span,
} from '@/lib/chart';
import {
    BAR_LIMITS,
    USUAL_BARS,
    calculationsOf,
    canBe,
    canGroup,
    freshQuestion,
    isDated,
    isNumeric,
    orderOf,
    withGroup,
    withKind,
    withAcross,
    columnsBetween,
    withMeasure,
    withOrder,
    withFilters,
    withStep,
    type Column,
    type Order,
    type TableLayer,
} from '@/lib/chart-editor';
import { t } from '@/lib/i18n';

interface Props {
    /** A new chart can have any `id` that no other on the page has. */
    chart: ChartPart;
    kind: ChartKind;
    /** The layers of its file that have a table, as `tables` of the draft's page names them. */
    layers: TableLayer[];
    onChange: (question: Question, kind: ChartKind) => void;
    /**
     * Whether bars can come in the order of their own values, such as one month after the other. A story draws those as a
     * line, because it stores no kind.
     */
    hasOrderedBars?: boolean;
}

/** Chooses what a chart shows of a dataset, and tries it. */
export default function ChartEditor({ chart, kind, layers, onChange, hasOrderedBars = false }: Props) {
    const [tried, setTried] = useState<string>();
    const { question } = chart;
    const layer = layers.find((layer) => layer.layer === (question.layer ?? 1));
    if (layers.length === 0) return <Text>{t('This dataset has no rows that a chart could count.')}</Text>;

    const columns = layer?.columns ?? [];
    const grouping = groupingOf(question);
    const by = columns.find((column) => column.name === grouping?.column);
    const change = (changed: Question) => onChange(changed, kind);
    // Not the id of the chart, which the server changes when it first saves it.
    const asked = JSON.stringify([kind, chart.version_id, questionKey(question)]);

    return (
        <div className="flex min-w-0 flex-col gap-4">
            {(layers.length > 1 || !layer) && (
                <Select
                    label={t('Layer')}
                    // A layer that this version does not have any more is shown as none, not as the first.
                    placeholder={t('Choose a layer')}
                    value={layer ? String(layer.layer) : ''}
                    onValueChange={(value) => {
                        const chosen = layers.find(({ layer }) => String(layer) === value);
                        if (!chosen) return;
                        const next = canBe(kind, chosen.columns) ? kind : 'number';
                        onChange(withKind(freshQuestion(chosen.layer), next, chosen.columns), next);
                    }}
                >
                    {layers.map(({ layer, name }) => (
                        <Select.Option key={layer} value={String(layer)}>
                            {name}
                        </Select.Option>
                    ))}
                </Select>
            )}

            <Radio.Group
                label={t('Show as')}
                variant="segmented"
                value={kind}
                onValueChange={(chosen) =>
                    onChange(withKind(question, chosen as ChartKind, columns), chosen as ChartKind)
                }
            >
                <Radio value="number" label={t('Number')} />
                <Radio value="bars" label={t('Bars')} disabled={!canBe('bars', columns)} />
                <Radio value="line" label={t('Line')} disabled={!canBe('line', columns)} />
            </Radio.Group>
            {layer && !canBe('line', columns) && (
                <Text size="sm">{t('A line needs a column of dates or numbers, and this layer has none.')}</Text>
            )}

            {kind === 'line' && columns.filter(isNumeric).length > 1 && (
                <Radio.Group
                    label={t('Where the points of the line are')}
                    value={question.across ? 'across' : 'column'}
                    onValueChange={(value) => {
                        const numbers = columns.filter(isNumeric).map(({ name }) => name);
                        const first = columns.find((column) => canGroup('line', column));
                        if (value === 'across') change(withAcross(question, numbers));
                        else if (first) change(inColumn(question, first));
                    }}
                >
                    <Radio value="column" label={t('In the values of one column')} />
                    <Radio value="across" label={t('In several columns, such as one for each year')} />
                </Radio.Group>
            )}

            {question.across ? (
                <Across question={question} columns={columns} onChange={change} />
            ) : (
                <Measure question={question} kind={kind} columns={columns} onChange={change} />
            )}

            {kind !== 'number' && !question.across && (
                <ColumnSelect
                    label={kind === 'line' ? t('Along the values of') : t('A bar for each value of')}
                    columns={columns.filter((column) => canGroup(kind, column))}
                    value={grouping?.column}
                    onChange={(column) => change(withGroup(question, column))}
                />
            )}
            {kind !== 'number' && by && (
                <Steps
                    key={JSON.stringify([chart.version_id, layer?.layer, by.name])}
                    question={question}
                    column={by}
                    onChange={change}
                />
            )}

            {kind === 'bars' && (
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <Select
                        label={t('Order of the bars')}
                        value={orderOf(question)}
                        onValueChange={(order) => change(withOrder(question, order as Order))}
                    >
                        <Select.Option value="highest">{t('Highest first')}</Select.Option>
                        <Select.Option value="lowest">{t('Lowest first')}</Select.Option>
                        {hasOrderedBars && (
                            <Select.Option value="own">{t('By the values of the column')}</Select.Option>
                        )}
                    </Select>
                    <Select
                        label={t('At most')}
                        value={String(question.limit ?? USUAL_BARS)}
                        onValueChange={(limit) => change({ ...question, limit: Number(limit) })}
                    >
                        {[...new Set([...BAR_LIMITS, question.limit ?? USUAL_BARS])].map((limit) => (
                            <Select.Option key={limit} value={String(limit)}>
                                {t(':count bars', { count: limit })}
                            </Select.Option>
                        ))}
                    </Select>
                </div>
            )}

            {layer && (
                <ChartFilters
                    // Its rows are those of one layer of one file.
                    key={JSON.stringify([chart.version_id, layer.layer])}
                    filters={question.filters ?? []}
                    columns={columns}
                    onChange={(filters) => change(withFilters(question, filters))}
                />
            )}

            {tried === asked ? (
                <Chart chart={chart} kind={kind} />
            ) : (
                <Button className="self-start" onClick={() => setTried(asked)}>
                    {t('Try the chart')}
                </Button>
            )}
        </div>
    );
}

const CALCULATIONS: Calculation[] = ['sum', 'mean', 'min', 'max', 'count'];

/** A line along the values of one column, from one across several. */
function inColumn(question: Question, column: Column): Question {
    const { across: _, ...rest } = question;

    return { ...withGroup(rest, column), in_order: true };
}

/** What is calculated on each column, and from which column to which. */
function Across({
    question,
    columns,
    onChange,
}: {
    question: Question;
    columns: Column[];
    onChange: (question: Question) => void;
}) {
    const across = question.across!;
    const numbers = columns.filter(isNumeric);
    const [first, last] = [across.columns[0], across.columns.at(-1)];
    const between = (one: string, other: string) => onChange(withAcross(question, columnsBetween(columns, one, other)));

    return (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <Select
                label={t('What to show')}
                value={across.of}
                onValueChange={(of) => onChange({ ...question, across: { ...across, of: of as Calculation } })}
            >
                {CALCULATIONS.map((calculation) => (
                    <Select.Option key={calculation} value={calculation}>
                        {t(measures[calculation], { column: '…' })}
                    </Select.Option>
                ))}
            </Select>
            <ColumnSelect
                label={t('From column')}
                columns={numbers}
                value={first}
                onChange={({ name }) => between(name, last ?? name)}
            />
            <ColumnSelect
                label={t('To column')}
                columns={numbers}
                value={last}
                onChange={({ name }) => between(first ?? name, name)}
            />
        </div>
    );
}

/** What is calculated, and from which column. */
function Measure({
    question,
    kind,
    columns,
    onChange,
}: {
    question: Question;
    kind: ChartKind;
    columns: Column[];
    onChange: (question: Question) => void;
}) {
    const summary = question.summaries?.[0];
    const of = (calculation: Calculation) =>
        columns.filter((column) => calculationsOf(kind, column).includes(calculation));

    return (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <Select
                label={t('What to show')}
                value={summary?.of ?? 'rows'}
                onValueChange={(value) => {
                    const calculation = CALCULATIONS.find((calculation) => calculation === value);
                    const possible = calculation ? of(calculation) : [];
                    const column = possible.find(({ name }) => name === summary?.column) ?? possible[0];
                    onChange(withMeasure(question, calculation && column && { of: calculation, column: column.name }));
                }}
            >
                <Select.Option value="rows">{t('Number of rows')}</Select.Option>
                {CALCULATIONS.filter((calculation) => of(calculation).length > 0).map((calculation) => (
                    <Select.Option key={calculation} value={calculation}>
                        {t(measures[calculation], { column: '…' })}
                    </Select.Option>
                ))}
            </Select>
            {summary && (
                <ColumnSelect
                    label={t('Column')}
                    columns={of(summary.of)}
                    value={summary.column}
                    onChange={({ name }) => onChange(withMeasure(question, { of: summary.of, column: name }))}
                />
            )}
        </div>
    );
}

/** How values that lie close to each other are put together. */
function Steps({
    question,
    column,
    onChange,
}: {
    question: Question;
    column: Column;
    onChange: (question: Question) => void;
}) {
    const step = groupingOf(question)?.step;
    // As it is typed, which is not always a number yet.
    const [typed, setTyped] = useState(typeof step === 'number' ? String(step) : '');

    if (isDated(column)) {
        return (
            <Select
                label={t('Put together by')}
                value={typeof step === 'string' ? step : 'none'}
                onValueChange={(value) => onChange(withStep(question, value === 'none' ? undefined : (value as Span)))}
            >
                <Select.Option value="day">{t('Day')}</Select.Option>
                <Select.Option value="month">{t('Month')}</Select.Option>
                <Select.Option value="year">{t('Year')}</Select.Option>
                <Select.Option value="none">{t('Not at all')}</Select.Option>
            </Select>
        );
    }
    if (!isNumeric(column)) return null;

    return (
        <Input
            type="number"
            min={0}
            step="any"
            label={t('Put together in steps of')}
            description={t(
                'With 10, the numbers from 0 to under 10 are one group. Leave it empty to keep each number.',
            )}
            value={typed}
            onChange={(event) => {
                setTyped(event.target.value);
                const size = Number(event.target.value);
                onChange(withStep(question, size > 0 && Number.isFinite(size) ? size : undefined));
            }}
        />
    );
}
