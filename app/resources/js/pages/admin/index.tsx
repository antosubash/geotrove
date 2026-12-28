import { Callout, Card, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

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
        { href: '/admin/accounts', name: 'Accounts', value: accounts.all, note: `${accounts.disabled} disabled` },
        { href: '/admin/storage', name: 'Storage used', value: stored, note: 'Originals and map copies' },
        { href: '/admin/conversions', name: 'Failed conversions', value: failed_this_week, note: 'In the last 7 days' },
    ];

    return (
        <AdminLayout title="Administration">
            {(warnings.length > 0 || !checked_lately) && (
                <ul className="mb-6 grid gap-3" aria-label="Warnings">
                    {!checked_lately && (
                        <li>
                            <Callout variant="warning" heading="The regular checks are not running">
                                <Callout.Text>Warnings come from the scheduler. Make sure that it runs.</Callout.Text>
                            </Callout>
                        </li>
                    )}
                    {warnings.map((warning) => (
                        <li key={warning.kind}>
                            <Callout
                                variant={warning.ended_at ? 'success' : 'warning'}
                                heading={warning.ended_at ? `Over: ${warning.title}` : warning.title}
                            >
                                <Callout.Text>
                                    {warning.message}{' '}
                                    {warning.ended_at
                                        ? `From ${dayAndTime(warning.since)} to ${dayAndTime(warning.ended_at)}.`
                                        : `Since ${dayAndTime(warning.since)}.`}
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
                These screens never show the titles or files of private datasets. Only their owners decide who sees
                them.
            </Text>
        </AdminLayout>
    );
}
