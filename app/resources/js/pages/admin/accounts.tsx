import { Badge, Button, Input, Modal, Heading, Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { MagnifyingGlassIcon } from '@fluxui-dev/react/icons';
import { Form, router } from '@inertiajs/react';
import { useState } from 'react';

import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';
import { day } from '@/lib/day';

interface Account {
    id: number;
    name: string;
    email: string;
    is_confirmed: boolean;
    is_admin: boolean;
    is_self: boolean;
    /** Only while the date lies ahead. */
    staff_until: string | null;
    last_login_at: string | null;
    disabled_at: string | null;
    stored: string;
}

interface Props {
    search: string;
    users: PaginationProps['paginator'] & { data: Account[] };
}

export default function Accounts({ search, users }: Props) {
    return (
        <AdminLayout title="Accounts">
            <Form action="/admin/accounts" method="get" className="mb-4 flex max-w-md gap-2">
                <Input
                    name="search"
                    type="search"
                    defaultValue={search}
                    icon={MagnifyingGlassIcon}
                    placeholder="Name or email"
                    aria-label="Search accounts"
                />
                <Button type="submit">Search</Button>
            </Form>

            {users.data.length === 0 ? (
                <Text>No account matches.</Text>
            ) : (
                <Table paginate={users}>
                    <Table.Columns>
                        <Table.Column>Account</Table.Column>
                        <Table.Column className="max-sm:hidden">Last sign-in</Table.Column>
                        <Table.Column className="max-sm:hidden">Storage</Table.Column>
                        <Table.Column align="end">
                            <span className="sr-only">Action</span>
                        </Table.Column>
                    </Table.Columns>
                    <Table.Rows>
                        {users.data.map((account) => (
                            <Table.Row key={account.id}>
                                <Table.Cell>
                                    <Person name={account.name} email={account.email}>
                                        {account.is_admin && <Badge size="sm">Administrator</Badge>}
                                        {account.staff_until && (
                                            <Badge size="sm" color="blue">
                                                Staff until {day(account.staff_until)}
                                            </Badge>
                                        )}
                                        {!account.is_confirmed && (
                                            <Badge size="sm" color="amber">
                                                Email not confirmed
                                            </Badge>
                                        )}
                                        {account.disabled_at && (
                                            <Badge size="sm" color="red">
                                                Disabled since {day(account.disabled_at)}
                                            </Badge>
                                        )}
                                    </Person>
                                    <Text size="sm" className="sm:hidden">
                                        {account.stored} ·{' '}
                                        {account.last_login_at
                                            ? `Last sign-in ${lastLogin(account)}`
                                            : lastLogin(account)}
                                    </Text>
                                </Table.Cell>
                                <Table.Cell className="max-sm:hidden">{lastLogin(account)}</Table.Cell>
                                <Table.Cell className="max-sm:hidden">{account.stored}</Table.Cell>
                                <Table.Cell align="end">{!account.is_self && <Action account={account} />}</Table.Cell>
                            </Table.Row>
                        ))}
                    </Table.Rows>
                </Table>
            )}
        </AdminLayout>
    );
}

function lastLogin({ last_login_at }: Account) {
    return last_login_at ? day(last_login_at) : 'Never signed in';
}

function Action({ account }: { account: Account }) {
    const [asking, setAsking] = useState(false);
    const [sending, setSending] = useState(false);
    const address = `/admin/accounts/${account.id}/disabled`;
    const options = {
        preserveScroll: true,
        onStart: () => setSending(true),
        onSuccess: () => setAsking(false),
        onFinish: () => setSending(false),
    };

    if (account.disabled_at) {
        return (
            <Button size="sm" disabled={sending} onClick={() => router.delete(address, options)}>
                Enable
            </Button>
        );
    }

    return (
        <Modal
            open={asking}
            onOpenChange={setAsking}
            className="max-w-md text-start whitespace-normal"
            trigger={<Button size="sm">Disable</Button>}
        >
            <Heading size="lg" className="wrap-anywhere">
                Disable the account of {account.name}?
            </Heading>
            <Text className="mt-2">
                They are signed out everywhere at once and cannot sign in again until you enable the account. Their
                access tokens end for good. Their datasets stay, and people they shared with keep their access.
            </Text>
            <div className="mt-6 flex justify-end gap-2">
                <Button variant="ghost" onClick={() => setAsking(false)}>
                    Cancel
                </Button>
                <Button variant="danger" disabled={sending} onClick={() => router.post(address, {}, options)}>
                    Disable
                </Button>
            </div>
        </Modal>
    );
}
