import { Card, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import AdminLayout from '@/layouts/AdminLayout';

interface Props {
    accounts: { all: number; disabled: number };
    stored: string;
    failed_this_week: number;
}

export default function Index({ accounts, stored, failed_this_week }: Props) {
    const figures = [
        { href: '/admin/accounts', name: 'Accounts', value: accounts.all, note: `${accounts.disabled} disabled` },
        { href: '/admin/storage', name: 'Storage used', value: stored, note: 'Originals and map copies' },
        { href: '/admin/conversions', name: 'Failed conversions', value: failed_this_week, note: 'In the last 7 days' },
    ];

    return (
        <AdminLayout title="Administration">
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
