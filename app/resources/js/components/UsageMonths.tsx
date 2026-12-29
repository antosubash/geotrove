import { Heading, Table, Text } from '@fluxui-dev/react';

import { formats, msg, t } from '@/lib/i18n';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import type { Month, Ways } from '@/lib/usage';

/** Each way in, with its colour. The colours were checked to stay apart for people who do not see all of them. */
const WAYS = [
    ['browser', msg('Browser'), 'bg-[#257de0] dark:bg-[#338ced]'],
    ['script', msg('Scripts'), 'bg-[#f47230] dark:bg-[#e76624]'],
    ['assistant', msg('Assistants'), 'bg-[#00b894] dark:bg-[#00a888]'],
] as const;

/** How often something was used in each month, newest first: as bars, and as a table with the same numbers. */
export default function UsageMonths({ months }: { months: Month[] }) {
    if (months.length === 0) return <Text>{t('Nothing has been counted yet.')}</Text>;

    return (
        <div className="flex flex-col gap-8">
            <ul className="flex flex-wrap gap-x-4 gap-y-1">
                {WAYS.map(([way, name, colour]) => (
                    <li key={way} className="flex items-center gap-2">
                        <span className={`size-3 rounded-sm ${colour}`} />
                        <Text size="sm">{t(name)}</Text>
                    </li>
                ))}
            </ul>
            <Numbers title={t('Openings')} months={months} of={(month) => month.opens} />
            <Numbers title={t('Downloads')} months={months} of={(month) => month.downloads} />
        </div>
    );
}

function Numbers({ title, months, of }: { title: string; months: Month[]; of: (month: Month) => Ways }) {
    const most = Math.max(1, ...months.map((month) => total(of(month))));

    return (
        <section className="flex flex-col gap-3">
            <Heading level={2}>{title}</Heading>

            {/* The table below says the same to a screen reader. */}
            <div aria-hidden className="flex flex-col gap-1">
                {months.map((month) => (
                    <div key={month.month} className="flex items-center gap-3">
                        <Text size="sm" className="w-20 shrink-0">
                            {named(month.month)}
                        </Text>
                        <div className="flex h-4 flex-1 gap-0.5">
                            {WAYS.map(([way, name, colour]) =>
                                of(month)[way] > 0 ? (
                                    <div
                                        key={way}
                                        title={`${t(name)}: ${count(of(month)[way])}`}
                                        className={`rounded-r-sm ${colour}`}
                                        style={{ width: `${(of(month)[way] / most) * 100}%` }}
                                    />
                                ) : null,
                            )}
                        </div>
                        <Text size="sm" className="w-12 shrink-0 text-end tabular-nums">
                            {count(total(of(month)))}
                        </Text>
                    </div>
                ))}
            </div>

            {/* Narrower on a phone, so that the longest names of the ways fit. */}
            <Table
                ref={scrollsByKeyboard}
                aria-label={title}
                className="max-sm:text-xs max-sm:[&_td]:px-1.5 max-sm:[&_th]:px-1.5"
            >
                <Table.Columns>
                    <Table.Column>{t('Month')}</Table.Column>
                    {WAYS.map(([way, name]) => (
                        <Table.Column key={way} align="end">
                            {t(name)}
                        </Table.Column>
                    ))}
                </Table.Columns>
                <Table.Rows>
                    {months.map((month) => (
                        <Table.Row key={month.month}>
                            <Table.Cell>{named(month.month)}</Table.Cell>
                            {WAYS.map(([way]) => (
                                <Table.Cell key={way} align="end" className="tabular-nums">
                                    {count(of(month)[way])}
                                </Table.Cell>
                            ))}
                        </Table.Row>
                    ))}
                </Table.Rows>
            </Table>
        </section>
    );
}

function total(ways: Ways): number {
    return ways.browser + ways.script + ways.assistant;
}

function count(number: number): string {
    return number.toLocaleString(formats());
}

/** The month is a month in UTC, as the days are. */
function named(month: string): string {
    return new Date(`${month}-01T00:00:00Z`).toLocaleDateString(formats(), {
        month: 'short',
        year: 'numeric',
        timeZone: 'UTC',
    });
}
