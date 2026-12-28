import { Card, Heading, Link, Pagination, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Head, router } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { rich, t } from '@/lib/i18n';
import { type Decided, outcomeOf, type Reason, reasonNames } from '@/lib/reports';

interface Report {
    id: string;
    reason: Reason;
    hides: boolean;
    note: string | null;
    created_at: string;
    decision: Decided | null;
    decided_at: string | null;
    /** Not once this person may no longer see it. */
    dataset: { id: string; title: string } | null;
}

interface Props {
    reports: PaginationProps['paginator'] & { data: Report[]; last_page: number };
}

/** What someone has reported about photos, and what became of it. */
export default function MyReports({ reports }: Props) {
    return (
        <AppLayout>
            <Head title={t('Photos you have reported')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Photos you have reported')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'The people who check a collection or an administrator decide about each report. They do not learn who sent it.',
                        )}
                    </Text>
                </div>

                {reports.data.length === 0 ? (
                    <Text>{t('You have not reported a photo yet.')}</Text>
                ) : (
                    <ul className="flex flex-col gap-4">
                        {reports.data.map((report) => (
                            <li key={report.id}>
                                <ReportCard report={report} />
                            </li>
                        ))}
                    </ul>
                )}
                {reports.last_page > 1 && (
                    <Pagination
                        paginator={reports}
                        onPageChange={(page) => router.get('/reports/mine', { page }, { preserveScroll: false })}
                    />
                )}
            </div>
        </AppLayout>
    );
}

function ReportCard({ report }: { report: Report }) {
    const date = day(report.created_at);

    return (
        <Card size="sm" className="flex flex-col gap-2">
            <Heading level={2} className="wrap-anywhere">
                {t(reasonNames[report.reason])}
            </Heading>
            <Text size="sm" className="wrap-anywhere">
                {report.dataset
                    ? rich('A photo in :collection, reported on :date', {
                          collection: <Link href={`/datasets/${report.dataset.id}`}>{report.dataset.title}</Link>,
                          date,
                      })
                    : t('Reported on :date', { date })}
            </Text>
            {report.note && (
                <Text className="whitespace-pre-line wrap-anywhere">{t('“:text”', { text: report.note })}</Text>
            )}
            <Text variant="strong">
                {report.decided_at && `${day(report.decided_at)}: `}
                {outcomeOf(report.decision, report.hides)}
            </Text>
        </Card>
    );
}
