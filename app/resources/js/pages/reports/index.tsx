import { Badge, Button, Callout, Card, Heading, Link, Text } from '@fluxui-dev/react';
import { CheckIcon, EyeIcon, EyeSlashIcon } from '@fluxui-dev/react/icons';
import { Head, router } from '@inertiajs/react';
import { useRef, useState } from 'react';

import DeletePhoto from '@/components/DeletePhoto';
import AppLayout from '@/layouts/AppLayout';
import { formats, rich, t, tc } from '@/lib/i18n';
import { addressOf, named, takenAt } from '@/lib/photos';
import { type Reason, reasonNames } from '@/lib/reports';

interface Report {
    id: string;
    reason: Reason;
    /** Whether others do not see the photo until someone has decided. */
    hides: boolean;
    note: string | null;
    created_at: string;
    dataset: { id: string; title: string };
    is_owner: boolean;
    photo: {
        id: string;
        name: string | null;
        run: string | null;
        taken_at: string | null;
        /** Only the owner can open one that is not covered. */
        state: 'waiting' | 'cleaned' | 'checked' | 'failed';
        withheld: boolean;
    };
}

interface Props {
    waiting: number;
    /** The first of them. */
    reports: Report[];
    /** Set when the page shows only those of one collection. */
    dataset: { id: string; title: string } | null;
}

type Decision = 'keep' | 'withhold' | 'corrected' | 'delete';

/** Everything that others have reported in the collections that this person checks. */
export default function Reports({ waiting, reports, dataset }: Props) {
    const heading = useRef<HTMLHeadingElement>(null);

    return (
        <AppLayout>
            <Head title={t('Reports')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1} ref={heading} tabIndex={-1} className="outline-none">
                        {t('Reports')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'Other people have reported these photos. What you decide counts at once. You do not see who sent a report.',
                        )}
                    </Text>
                    {dataset && (
                        <Text className="wrap-anywhere">
                            {rich('Only those of :collection. :all', {
                                collection: <Link href={`/datasets/${dataset.id}`}>{dataset.title}</Link>,
                                all: <Link href="/reports">{t('Show all')}</Link>,
                            })}
                        </Text>
                    )}
                </div>

                {reports.length === 0 ? (
                    <Text>{t('No report waits for you.')}</Text>
                ) : (
                    <>
                        <Text role="status">{tc(waiting, ':count report waits.', ':count reports wait.')}</Text>
                        <ul className="flex flex-col gap-4">
                            {reports.map((report) => (
                                <li key={report.id}>
                                    <ReportCard report={report} onDecided={() => heading.current?.focus()} />
                                </li>
                            ))}
                        </ul>
                        {waiting > reports.length && (
                            <Text>{t('The next ones appear here once you have decided about these.')}</Text>
                        )}
                    </>
                )}
            </div>
        </AppLayout>
    );
}

function ReportCard({ report, onDecided }: { report: Report; onDecided: () => void }) {
    const [deciding, setDeciding] = useState<Decision>();
    const [problem, setProblem] = useState('');
    const photo = named([report.photo])[0]!;

    /** Rejects with what to tell the person. */
    const decide = (decision: Decision) =>
        new Promise<void>((resolve, reject) => {
            setDeciding(decision);
            setProblem('');
            router.post(
                `/reports/${report.id}/decision`,
                // Which copy this person has looked at.
                { decision, run: report.photo.run },
                {
                    preserveScroll: true,
                    preserveState: true,
                    onSuccess: () => {
                        onDecided();
                        resolve();
                    },
                    onError: (errors) => reject(new Error(Object.values(errors)[0])),
                    onHttpException: (response) => {
                        reject(
                            new Error(
                                response.status === 409 || response.status === 404
                                    ? t(
                                          'Someone else has decided about this report or covered the photo again. Reload the page.',
                                      )
                                    : t('The server could not store it. Try again in a moment.'),
                            ),
                        );
                        return false;
                    },
                    onNetworkError: () => {
                        reject(new Error(t('The connection was lost.')));
                        return false;
                    },
                    onFinish: () => setDeciding(undefined),
                },
            );
        });
    const button = (decision: Decision) => ({
        loading: deciding === decision,
        disabled: deciding !== undefined,
        className: 'grow sm:grow-0',
        onClick: (event: React.MouseEvent) => {
            // The second click of a double click would fall on the report that moves up.
            if (event.detail < 2) decide(decision).catch((error: Error) => setProblem(error.message));
        },
    });

    return (
        <Card size="sm" className="flex flex-col gap-4">
            <div className="flex flex-col gap-2">
                <div className="flex flex-wrap items-start justify-between gap-2">
                    <Heading level={2} className="min-w-0 wrap-anywhere">
                        {t(reasonNames[report.reason])}
                    </Heading>
                    {report.hides && <Badge size="sm">{t('Hidden from others')}</Badge>}
                </div>
                <Text size="sm" className="wrap-anywhere">
                    {rich(':photo in :collection, reported on :date', {
                        photo: photo.name,
                        collection: <Link href={`/datasets/${report.dataset.id}`}>{report.dataset.title}</Link>,
                        date: new Date(report.created_at).toLocaleDateString(formats(), { dateStyle: 'medium' }),
                    })}
                </Text>
                {report.note && (
                    <Text variant="strong" className="whitespace-pre-line wrap-anywhere">
                        {t('“:text”', { text: report.note })}
                    </Text>
                )}
            </div>

            {photo.state === 'cleaned' || photo.state === 'checked' ? (
                <Link href={addressOf(photo, 'full')} target="_blank" className="block">
                    <img
                        src={addressOf(photo, 'medium')}
                        alt={photo.name}
                        loading="lazy"
                        className="max-h-[50dvh] min-h-40 w-full rounded-lg bg-zinc-100 object-contain dark:bg-zinc-800"
                    />
                </Link>
            ) : (
                <Text>
                    {photo.state === 'failed'
                        ? t(
                              'This photo could not be covered again. Its owner can try once more on the page of the collection.',
                          )
                        : t('This photo waits to be covered again.')}
                </Text>
            )}
            {photo.taken_at && <Text size="sm">{t('Taken :date', { date: takenAt(photo.taken_at) })}</Text>}
            {photo.withheld ? (
                <Text>
                    {t('This photo is withheld. It stays so until you stop that on the page where photos are checked.')}
                </Text>
            ) : (
                photo.state !== 'checked' && <Text>{t('Others see this photo only once it is checked again.')}</Text>
            )}

            {problem && (
                <div role="alert">
                    <Callout variant="danger" heading={problem} />
                </div>
            )}
            <div className="flex flex-wrap items-center gap-2">
                <Button icon={report.hides ? EyeIcon : undefined} {...button('keep')}>
                    {report.hides ? t('Nothing is wrong, show it') : t('Nothing is wrong')}
                </Button>
                <Button icon={CheckIcon} {...button('corrected')}>
                    {t('I have corrected it')}
                </Button>
                {!photo.withheld && (
                    <Button icon={EyeSlashIcon} {...button('withhold')}>
                        {t('Withhold')}
                    </Button>
                )}
                {report.is_owner && (
                    <DeletePhoto name={photo.name} focusAfter={() => null} onDelete={() => decide('delete')} />
                )}
            </div>
        </Card>
    );
}
