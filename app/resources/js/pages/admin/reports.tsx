import { Badge, Button, Callout, Card, Heading, Text } from '@/components/ui';
import { EyeIcon, EyeSlashIcon } from '@heroicons/react/16/solid';
import { useRef, useState } from 'react';

import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';
import { day } from '@/lib/day';
import { t, tc } from '@/lib/i18n';
import { type Reason, reasonNames } from '@/lib/reports';
import { useDecision } from '@/lib/use-decision';

interface Report {
    id: string;
    reason: Reason;
    /** Whether others do not see the photo until someone has decided. */
    hides: boolean;
    note: string | null;
    created_at: string;
    /** Who owns the collection. */
    owner: string;
    email: string;
    /** The copy that is shown now. */
    run: string | null;
    withheld: boolean;
}

interface Props {
    waiting: number;
    /** The first of them. */
    reports: Report[];
}

/** The reports of all collections, for the case that nobody who checks them decides. */
export default function Reports({ waiting, reports }: Props) {
    const heading = useRef<HTMLHeadingElement>(null);

    return (
        <AdminLayout title={t('Reported photos')}>
            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="lg" level={2} ref={heading} tabIndex={-1} className="outline-none">
                        {t('Reported photos')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'Those who check a collection decide about its reports. Step in here if they do not. When you look at a photo that is not open to you, the owner sees that in the access log.',
                        )}
                    </Text>
                </div>

                {reports.length === 0 ? (
                    <Text>{t('No report waits.')}</Text>
                ) : (
                    <>
                        <Text role="status">{tc(waiting, ':count report waits.', ':count reports wait.')}</Text>
                        <ul className="flex flex-col gap-4">
                            {reports.map((report) => (
                                // Another copy of the photo has to be looked at anew.
                                <li key={`${report.id}-${report.run}`}>
                                    <ReportCard report={report} onDecided={() => heading.current?.focus()} />
                                </li>
                            ))}
                        </ul>
                        {waiting > reports.length && (
                            <Text>{t('The next ones appear here once some of these are decided.')}</Text>
                        )}
                    </>
                )}
            </div>
        </AdminLayout>
    );
}

function ReportCard({ report, onDecided }: { report: Report; onDecided: () => void }) {
    const [photo, setPhoto] = useState<'closed' | 'opening' | 'open' | 'failed'>('closed');
    const { button, problem } = useDecision<'keep' | 'withhold'>(
        `/admin/reports/${report.id}/decision`,
        report.run,
        onDecided,
    );

    // One that is withheld stays so.
    const willShow = report.hides && !report.withheld;

    return (
        <Card size="sm" className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
                <div className="flex flex-wrap items-start justify-between gap-2">
                    <Heading level={3} className="min-w-0 wrap-anywhere">
                        {t(reasonNames[report.reason])}
                    </Heading>
                    {report.hides && <Badge size="sm">{t('Hidden from others')}</Badge>}
                </div>
                <Text size="sm">{t('Reported on :date', { date: day(report.created_at) })}</Text>
                {report.note && (
                    <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                        {t('“:text”', { text: report.note })}
                    </Text>
                )}
                <div>
                    <Text size="sm">{t('Owner of the collection')}</Text>
                    <Person name={report.owner} email={report.email} />
                </div>
            </div>

            {(photo === 'opening' || photo === 'open') && (
                <img
                    src={`/admin/reports/${report.id}/image`}
                    alt={t('The reported photo')}
                    onLoad={() => setPhoto('open')}
                    onError={() => setPhoto('failed')}
                    className="max-h-[80dvh] min-h-40 w-full rounded-lg bg-zinc-100 object-contain dark:bg-zinc-800"
                />
            )}
            {photo === 'failed' && (
                <div role="alert">
                    <Callout
                        variant="danger"
                        heading={t('The photo could not be opened. Reload the page: someone may have decided already.')}
                    />
                </div>
            )}
            {report.withheld && (
                <Text>{t('This photo is withheld. Only those who check the collection can end that.')}</Text>
            )}

            {problem && (
                <div role="alert">
                    <Callout variant="danger" heading={problem} />
                </div>
            )}
            <div className="flex flex-wrap items-center gap-2">
                {photo === 'open' ? (
                    <>
                        <Button icon={willShow ? EyeIcon : undefined} {...button('keep')}>
                            {willShow ? t('Nothing is wrong, show it') : t('Nothing is wrong')}
                        </Button>
                        {!report.withheld && (
                            <Button icon={EyeSlashIcon} {...button('withhold')}>
                                {t('Withhold')}
                            </Button>
                        )}
                    </>
                ) : (
                    <Button
                        icon={EyeIcon}
                        loading={photo === 'opening'}
                        onClick={() => setPhoto('opening')}
                        className="grow sm:grow-0"
                    >
                        {t('Look at the photo')}
                    </Button>
                )}
            </div>
        </Card>
    );
}
