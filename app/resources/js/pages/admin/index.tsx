import { Callout, Card, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import { t } from '@/lib/i18n';
import AdminLayout from '@/layouts/AdminLayout';
import { dayAndTime } from '@/lib/day';

interface Warning {
    kind: string;
    title: string;
    message: string;
    since: string;
    ended_at: string | null;
}

interface Props {
    warnings: Warning[];
    /** False if the regular checks do not run, so that no warning would show. */
    checked_lately: boolean;
    accounts: { all: number; disabled: number };
    stored: string;
    failed_this_week: number;
}

export default function Index({ accounts, stored, failed_this_week, warnings, checked_lately }: Props) {
    const figures = [
        {
            href: '/admin/accounts',
            name: t('Accounts'),
            value: accounts.all,
            note: t(':count disabled', { count: accounts.disabled }),
        },
        { href: '/admin/storage', name: t('Storage used'), value: stored, note: t('Originals and map copies') },
        {
            href: '/admin/conversions',
            name: t('Failed conversions'),
            value: failed_this_week,
            note: t('In the last 7 days'),
        },
    ];

    return (
        <AdminLayout title={t('Administration')}>
            {(warnings.length > 0 || !checked_lately) && (
                <ul className="mb-6 grid gap-3" aria-label={t('Warnings')}>
                    {!checked_lately && (
                        <li>
                            <Callout variant="warning" heading={t('The regular checks are not running')}>
                                <Callout.Text>
                                    {t('Warnings come from the scheduler. Make sure that it runs.')}
                                </Callout.Text>
                            </Callout>
                        </li>
                    )}
                    {warnings.map((warning) => (
                        <li key={warning.kind}>
                            <Callout
                                variant={warning.ended_at ? 'success' : 'warning'}
                                heading={warning.ended_at ? t('Over: :title', { title: warning.title }) : warning.title}
                            >
                                <Callout.Text>
                                    {warning.message}{' '}
                                    {warning.ended_at
                                        ? t('From :from to :to.', {
                                              from: dayAndTime(warning.since),
                                              to: dayAndTime(warning.ended_at),
                                          })
                                        : t('Since :date.', { date: dayAndTime(warning.since) })}
                                </Callout.Text>
                            </Callout>
                        </li>
                    ))}
                </ul>
            )}
            <ul className="grid gap-4 sm:grid-cols-3">
                {figures.map(({ href, name, value, note }) => (
                    <li key={href}>
                        <Link href={href} className="block">
                            <Card className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                <Text>{name}</Text>
                                <Heading size="xl" className="mt-1">
                                    {value}
                                </Heading>
                                <Text size="sm" className="mt-1">
                                    {note}
                                </Text>
                            </Card>
                        </Link>
                    </li>
                ))}
            </ul>
            <Text className="mt-6">
                {t(
                    'These screens never show the titles or files of private datasets. Only their owners decide who sees them.',
                )}
            </Text>
        </AdminLayout>
    );
}
