import { Button, Heading, Table, Text } from '@/components/ui';
import { lazy, Suspense, useEffect, useState } from 'react';

import NeedsTwoStep from '@/components/NeedsTwoStep';
import {
    barsOf,
    groupingOf,
    groupName,
    lineOf,
    measureName,
    questionKey,
    valueOf,
    valueText,
    type Answer,
    type ChartKind,
    type ChartPart,
} from '@/lib/chart';
import { answerTo, type Asked } from '@/lib/chart-answer';
import { conditionText } from '@/lib/chart-filters';
import { currentLanguage, formats, t, tc } from '@/lib/i18n';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';

/** Only a page with a line loads the library that draws it. Without it, the table still has the numbers. */
const ChartLine = lazy(() => import('@/components/ChartLine').catch(() => ({ default: NoLine })));

/** The bars that are shown before a reader asks for all. */
const FIRST_BARS = 20;

interface Props {
    chart: ChartPart;
    kind: ChartKind;
    title?: string | null;
    /** The page where people read it, such as `/presentations/…`. Without it, the file is asked, which only its author does and which counts as a question. */
    readAt?: string;
    /** The level of the heading of its title. */
    level?: 2 | 3;
    /** The value that the reader chose on a dashboard. */
    choice?: string | null;
}

/** “a, b and c” in the words of the reader. */
const listed = (parts: string[]) => new Intl.ListFormat(currentLanguage()).format(parts);

/** A number, bars or a line from the rows of a dataset. Each loads on its own, and says itself if it cannot. */
export default function Chart({ chart, kind, title, readAt, level = 3, choice }: Props) {
    const [tries, setTries] = useState(0);
    // What is asked. An answer to anything else is not shown.
    // An author's chart is asked of the file, where neither its id nor the way the question is written matters.
    const asking = JSON.stringify([
        readAt,
        readAt ? chart : [chart.version_id, questionKey(chart.question)],
        tries,
        choice,
    ]);
    const [answered, setAnswered] = useState<{ to: string; asked: Asked }>();
    const asked = answered?.to === asking ? answered.asked : undefined;

    useEffect(() => {
        const left = new AbortController();
        // The chart as it is, not as it was compared.
        void answerTo(chart, readAt, left.signal, choice).then((found) => {
            if (!left.signal.aborted) setAnswered({ to: asking, asked: found });
        });

        return () => left.abort();
    }, [asking]);

    const { question } = chart;
    const measure = measureName(question);
    const column = groupingOf(question)?.column;
    const what = column === undefined ? measure : t(':measure by “:column”', { measure, column });

    const conditions = (question.filters ?? []).map(conditionText);

    const hasNumber = kind === 'number' && !!asked && 'answer' in asked && asked.answer.groups.length > 0;

    return (
        <figure className="flex min-w-0 flex-col gap-3" aria-busy={!asked}>
            {/* A number stands above what it says, once it is there. */}
            <figcaption className={hasNumber ? 'order-last' : ''}>
                {title && (
                    <Heading level={level} className="wrap-anywhere">
                        {title}
                    </Heading>
                )}
                <Text size="sm" className="wrap-anywhere">
                    {what}
                </Text>
                {conditions.length > 0 && (
                    <Text size="sm" className="wrap-anywhere">
                        {t('Only rows where :conditions.', { conditions: listed(conditions) })}
                    </Text>
                )}
            </figcaption>
            {!asked ? (
                <Text role="status">{t('Loading the numbers…')}</Text>
            ) : 'answer' in asked ? (
                <Drawn answer={asked.answer} chart={chart} kind={kind} label={title || what} />
            ) : asked.failure === 'two-step' ? (
                <NeedsTwoStep />
            ) : (
                <div role="status" className="flex flex-col items-start gap-3">
                    <Text className="wrap-anywhere">{asked.failure}</Text>
                    <Button size="sm" onClick={() => setTries(tries + 1)}>
                        {t('Try again')}
                    </Button>
                </div>
            )}
        </figure>
    );
}

function Drawn({ answer, chart, kind, label }: { answer: Answer; chart: ChartPart; kind: ChartKind; label: string }) {
    const [group] = answer.groups;
    if (!group) return <Text>{t('No rows fit this chart.')}</Text>;
    if (kind === 'number') {
        const text = valueText(valueOf(group));
        // The first or last of some texts wraps like any text.
        const smallest = text.length > 20 ? 1.125 : 0.75;

        return (
            <div className="@container">
                <p
                    className="font-brand leading-tight font-bold wrap-anywhere text-zinc-800 dark:text-white"
                    // As large as it fits on one line, since a number on two lines is easily misread.
                    style={{ fontSize: `clamp(${smallest}rem, ${150 / text.length}cqi, 2.5rem)` }}
                >
                    {text}
                </p>
            </div>
        );
    }

    const more = answer.group_count - answer.groups.length;

    return (
        <>
            {kind === 'line' ? (
                <TheLine answer={answer} chart={chart} label={label} />
            ) : (
                <Bars answer={answer} chart={chart} />
            )}
            {more > 0 && (
                <Text size="sm">
                    {tc(more, ':count more group is not shown.', ':count more groups are not shown.')}
                </Text>
            )}
            <Numbers answer={answer} chart={chart} label={label} />
        </>
    );
}

function TheLine({ answer, chart, label }: { answer: Answer; chart: ChartPart; label: string }) {
    const line = lineOf(chart.question, answer);

    return (
        <>
            {line.points.some((point) => point.value !== null) ? (
                <Suspense fallback={<div className="h-64" />}>
                    <ChartLine line={line} label={label} />
                </Suspense>
            ) : (
                <Text>{t('There is no number to draw.')}</Text>
            )}
            {line.infinite > 0 && (
                <Text size="sm" className="wrap-anywhere">
                    {tc(
                        line.infinite,
                        ':count row has an infinite value in “:column”, so it is not on the line.',
                        ':count rows have an infinite value in “:column”, so they are not on the line.',
                        { column: groupingOf(chart.question)?.column ?? '' },
                    )}
                </Text>
            )}
            {line.unplaced > 0 && (
                <Text size="sm" className="wrap-anywhere">
                    {tc(
                        line.unplaced,
                        ':count row has no value in “:column”, so it is not on the line.',
                        ':count rows have no value in “:column”, so they are not on the line.',
                        { column: groupingOf(chart.question)?.column ?? '' },
                    )}
                </Text>
            )}
        </>
    );
}

function NoLine() {
    return <Text>{t('The line cannot be drawn now. The table has its numbers.')}</Text>;
}

function Bars({ answer, chart }: { answer: Answer; chart: ChartPart }) {
    const [isWhole, setIsWhole] = useState(false);
    const bars = barsOf(chart.question, answer);

    return (
        <>
            <ul className="flex flex-col gap-3">
                {(isWhole ? bars : bars.slice(0, FIRST_BARS)).map((bar, index) => (
                    // Two groups can have the same name, as long texts are cut off.
                    <li key={index}>
                        <div className="flex items-baseline justify-between gap-4 text-sm text-zinc-800 dark:text-white">
                            <span className="min-w-0 wrap-anywhere">{bar.name}</span>
                            <span className="max-w-1/2 shrink-0 wrap-anywhere tabular-nums">{bar.text}</span>
                        </div>
                        <div className="mt-1 h-3">
                            {/* Zero has a mark too, but no value has none. */}
                            {bar.value !== null && (
                                <div
                                    className="h-full min-w-px rounded-sm bg-[#257de0] [print-color-adjust:exact] dark:bg-[#338ced]"
                                    style={{ marginInlineStart: `${bar.start}%`, width: `${bar.size}%` }}
                                />
                            )}
                        </div>
                    </li>
                ))}
            </ul>
            {bars.length > FIRST_BARS && !isWhole && (
                <Button size="sm" className="self-start" onClick={() => setIsWhole(true)}>
                    {t('Show all :count bars', { count: bars.length })}
                </Button>
            )}
        </>
    );
}

/** The same numbers as text. */
function Numbers({ answer, chart, label }: { answer: Answer; chart: ChartPart; label: string }) {
    const { question } = chart;
    const grouping = groupingOf(question);
    const hasSummary = Boolean(question.summaries?.length || question.across);

    return (
        <details>
            <summary className="cursor-pointer text-sm text-zinc-500 dark:text-zinc-300">
                {t('The numbers as a table')}
            </summary>
            <div className="mt-2 max-h-96 overflow-y-auto">
                <Table ref={scrollsByKeyboard} aria-label={label}>
                    <Table.Columns>
                        <Table.Column>{question.across ? t('Column') : grouping?.column}</Table.Column>
                        {hasSummary && <Table.Column align="end">{measureName(question)}</Table.Column>}
                        <Table.Column align="end">{t('Rows')}</Table.Column>
                    </Table.Columns>
                    <Table.Rows>
                        {answer.groups.map((group, index) => (
                            <Table.Row key={index}>
                                <Table.Cell className="min-w-32 whitespace-normal wrap-anywhere">
                                    {groupName(group.values[0] ?? null, grouping?.step)}
                                </Table.Cell>
                                {hasSummary && (
                                    <Table.Cell align="end" className="tabular-nums">
                                        {valueText(valueOf(group))}
                                    </Table.Cell>
                                )}
                                <Table.Cell align="end" className="tabular-nums">
                                    {group.rows.toLocaleString(formats())}
                                </Table.Cell>
                            </Table.Row>
                        ))}
                    </Table.Rows>
                </Table>
            </div>
        </details>
    );
}
