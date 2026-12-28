import { Button, Input, Link, Heading, Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import PagesOfList from '@/components/PagesOfList';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import AdminLayout from '@/layouts/AdminLayout';
import { t, tc } from '@/lib/i18n';

interface Props {
    groups: PaginationProps['paginator'] & { data: { id: number; name: string; members: number }[] };
}

export default function Index({ groups }: Props) {
    return (
        <AdminLayout title={t('Groups')}>
            <Text className="mb-6 max-w-2xl">
                {t(
                    'Owners can share a dataset or a project with a whole group. Whoever joins the group can open it at once, and whoever leaves cannot any more.',
                )}
            </Text>

            {groups.data.length === 0 ? (
                <Text>{t('There is no group yet.')}</Text>
            ) : (
                <>
                    <Table ref={scrollsByKeyboard}>
                        <Table.Columns>
                            <Table.Column>{t('Group')}</Table.Column>
                            <Table.Column align="end">{t('People')}</Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {groups.data.map((group) => (
                                <Table.Row key={group.id}>
                                    <Table.Cell className="whitespace-normal wrap-anywhere">
                                        <Link href={`/admin/groups/${group.id}`}>{group.name}</Link>
                                    </Table.Cell>
                                    <Table.Cell align="end">
                                        {tc(group.members, ':count person', ':count people')}
                                    </Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                    <PagesOfList of={groups} />
                </>
            )}

            <Form action="/admin/groups" method="post" className="mt-8 flex max-w-xl flex-col gap-4">
                <Heading size="lg" level={2}>
                    {t('New group')}
                </Heading>
                <Input
                    name="name"
                    label={t('Name')}
                    description={t(
                        'Staff see the names of all groups when they share something, and others those of their own groups.',
                    )}
                    maxLength={255}
                    required
                />
                <Button type="submit" variant="primary" className="self-start">
                    {t('Create group')}
                </Button>
            </Form>
        </AdminLayout>
    );
}
