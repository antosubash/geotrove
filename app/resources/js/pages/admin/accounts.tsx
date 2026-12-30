import { Badge, Button, Input, Modal, Heading, Table, Text } from '@/components/ui';
import { MagnifyingGlassIcon } from '@heroicons/react/20/solid';
import { Form, router } from '@inertiajs/react';
import { useState } from 'react';

import PagesOfList, { type Paginator } from '@/components/PagesOfList';
import { t } from '@/lib/i18n';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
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
    /** Nothing if there is no limit. */
    limit: string | null;
    /** In gigabytes. Nothing if the usual limit holds. */
    own_limit: number | null;
}

interface Props {
    search: string;
    usual_limit: string | null;
    users: Paginator & { data: Account[] };
}

export default function Accounts({ search, usual_limit, users }: Props) {
    return (
        <AdminLayout title={t('Accounts')}>
            <Form action="/admin/accounts" method="get" className="mb-4 flex max-w-md gap-2">
                <Input
                    name="search"
                    type="search"
                    defaultValue={search}
                    icon={MagnifyingGlassIcon}
                    placeholder={t('Name or email')}
                    aria-label={t('Search accounts')}
                />
                <Button type="submit">{t('Search')}</Button>
            </Form>

            {users.data.length === 0 ? (
                <Text>{t('No account matches.')}</Text>
            ) : (
                <>
                    <Table ref={scrollsByKeyboard}>
                        <Table.Columns>
                            <Table.Column>{t('Account')}</Table.Column>
                            <Table.Column className="max-sm:hidden">{t('Last sign-in')}</Table.Column>
                            <Table.Column className="max-sm:hidden">{t('Storage')}</Table.Column>
                            <Table.Column align="end" className="relative">
                                <span className="sr-only">{t('Action')}</span>
                            </Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {users.data.map((account) => (
                                <Table.Row key={account.id}>
                                    <Table.Cell>
                                        <Person name={account.name} email={account.email}>
                                            {account.is_admin && <Badge size="sm">{t('Administrator')}</Badge>}
                                            {account.staff_until && (
                                                <Badge size="sm" color="blue">
                                                    {t('Staff until :date', { date: day(account.staff_until) })}
                                                </Badge>
                                            )}
                                            {!account.is_confirmed && (
                                                <Badge size="sm" color="amber">
                                                    {t('Email not confirmed')}
                                                </Badge>
                                            )}
                                            {account.disabled_at && (
                                                <Badge size="sm" color="red">
                                                    {t('Disabled since :date', { date: day(account.disabled_at) })}
                                                </Badge>
                                            )}
                                        </Person>
                                        <Text size="sm" className="sm:hidden">
                                            {storage(account)} ·{' '}
                                            {account.last_login_at
                                                ? t('Last sign-in :date', { date: lastLogin(account) })
                                                : lastLogin(account)}
                                        </Text>
                                    </Table.Cell>
                                    <Table.Cell className="max-sm:hidden">{lastLogin(account)}</Table.Cell>
                                    <Table.Cell className="max-sm:hidden">{storage(account)}</Table.Cell>
                                    <Table.Cell align="end">
                                        <div className="flex justify-end gap-2 max-sm:flex-col max-sm:items-end">
                                            <StorageLimit account={account} usual={usual_limit} />
                                            {!account.is_self && <Action account={account} />}
                                        </div>
                                    </Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                    <PagesOfList of={users} />
                </>
            )}
        </AdminLayout>
    );
}

function storage({ stored, limit }: Account) {
    return limit === null ? stored : t(':stored of :limit', { stored, limit });
}

function StorageLimit({ account, usual }: { account: Account; usual: string | null }) {
    const [open, setOpen] = useState(false);

    return (
        <Modal
            open={open}
            onOpenChange={setOpen}
            aria-label={t('Storage limit of :name', { name: account.name })}
            className="max-w-md text-start whitespace-normal"
            trigger={
                <Button size="sm" aria-label={t('Storage limit of :name', { name: account.name })}>
                    {t('Limit')}
                </Button>
            }
        >
            <Heading size="lg" className="wrap-anywhere">
                {t('Storage limit of :name', { name: account.name })}
            </Heading>
            <Form
                action={`/admin/accounts/${account.id}/storage-limit`}
                method="put"
                options={{ preserveScroll: true }}
                onSuccess={() => setOpen(false)}
                disableWhileProcessing
                className="mt-4 flex flex-col gap-6"
            >
                <Input
                    name="gigabytes"
                    label={t('Limit in GB')}
                    description={t(
                        'They use :stored, without unfinished uploads and imports. Leave this empty for the usual limit, which is :limit. Files that are there already stay, whatever the limit.',
                        { stored: account.stored, limit: usual ?? t('not set') },
                    )}
                    type="number"
                    min={0}
                    max={1_000_000}
                    step="any"
                    defaultValue={account.own_limit ?? ''}
                />
                <div className="flex justify-end gap-2">
                    <Button variant="ghost" onClick={() => setOpen(false)}>
                        {t('Cancel')}
                    </Button>
                    <Button type="submit" variant="primary">
                        {t('Save')}
                    </Button>
                </div>
            </Form>
        </Modal>
    );
}

function lastLogin({ last_login_at }: Account) {
    return last_login_at ? day(last_login_at) : t('Never signed in');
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
                {t('Enable')}
            </Button>
        );
    }

    return (
        <Modal
            open={asking}
            onOpenChange={setAsking}
            aria-label={t('Disable the account of :name?', { name: account.name })}
            className="max-w-md text-start whitespace-normal"
            trigger={<Button size="sm">{t('Disable')}</Button>}
        >
            <Heading size="lg" className="wrap-anywhere">
                {t('Disable the account of :name?', { name: account.name })}
            </Heading>
            <Text className="mt-2">
                {t(
                    'They are signed out everywhere at once and cannot sign in again until you enable the account. Their access tokens end for good. Their datasets stay, and people they shared with keep their access.',
                )}
            </Text>
            <div className="mt-6 flex justify-end gap-2">
                <Button variant="ghost" onClick={() => setAsking(false)}>
                    {t('Cancel')}
                </Button>
                <Button variant="danger" disabled={sending} onClick={() => router.post(address, {}, options)}>
                    {t('Disable')}
                </Button>
            </div>
        </Modal>
    );
}
