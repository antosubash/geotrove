import { Badge, Button, Heading, Input, Modal, Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import PagesOfList from '@/components/PagesOfList';
import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';
import { t, tc } from '@/lib/i18n';

interface Member {
    id: number;
    name: string;
    email: string;
    is_self: boolean;
    is_disabled: boolean;
}

interface Props {
    group: { id: number; name: string };
    members: PaginationProps['paginator'] & { data: Member[]; total: number };
    /** How many datasets the group can open. */
    reaches: number;
}

export default function Show({ group, members, reaches }: Props) {
    const url = `/admin/groups/${group.id}`;

    return (
        <AdminLayout title={group.name}>
            <div className="flex max-w-3xl flex-col gap-8">
                <div>
                    <Heading size="lg" level={2} className="wrap-anywhere">
                        {group.name}
                    </Heading>
                    <Text className="mt-2">
                        {reaches === 0
                            ? t('No dataset is open to this group yet.')
                            : tc(
                                  reaches,
                                  ':count dataset is open to this group.',
                                  ':count datasets are open to this group.',
                              )}{' '}
                        {t(
                            'The owner of a dataset that is open to the group sees each change you make here and, when someone in the group opens it, who added them.',
                        )}
                    </Text>
                </div>

                {members.total === 0 ? (
                    <Text>{t('Nobody is in this group.')}</Text>
                ) : (
                    <>
                        <Table ref={scrollsByKeyboard}>
                            <Table.Columns>
                                <Table.Column>{t('Person')}</Table.Column>
                                <Table.Column align="end" className="relative">
                                    <span className="sr-only">{t('Action')}</span>
                                </Table.Column>
                            </Table.Columns>
                            <Table.Rows>
                                {members.data.map((member) => (
                                    <Table.Row key={member.id}>
                                        <Table.Cell>
                                            <Person name={member.name} email={member.email}>
                                                {member.is_self && <Badge size="sm">{t('You')}</Badge>}
                                                {member.is_disabled && (
                                                    <Badge size="sm" color="red">
                                                        {t('Disabled')}
                                                    </Badge>
                                                )}
                                            </Person>
                                        </Table.Cell>
                                        <Table.Cell align="end">
                                            <Form
                                                action={`${url}/members/${member.id}`}
                                                method="delete"
                                                options={{ preserveScroll: true }}
                                            >
                                                <Button
                                                    type="submit"
                                                    size="sm"
                                                    aria-label={t('Remove :name from the group', { name: member.name })}
                                                >
                                                    {t('Remove')}
                                                </Button>
                                            </Form>
                                        </Table.Cell>
                                    </Table.Row>
                                ))}
                            </Table.Rows>
                        </Table>
                        <PagesOfList of={members} />
                    </>
                )}

                <Form
                    action={`${url}/members`}
                    method="post"
                    options={{ preserveScroll: true }}
                    resetOnSuccess
                    className="flex max-w-xl flex-col gap-4"
                >
                    <Heading size="lg" level={2}>
                        {t('Add a person')}
                    </Heading>
                    <Input
                        name="email"
                        type="email"
                        label={t('Email address')}
                        description={
                            reaches === 0
                                ? t('They can open what is shared with the group later.')
                                : tc(
                                      reaches,
                                      'This opens :count dataset to them at once, and what is shared with the group later.',
                                      'This opens :count datasets to them at once, and what is shared with the group later.',
                                  )
                        }
                        maxLength={255}
                        required
                    />
                    <Button type="submit" variant="primary" className="self-start">
                        {t('Add to the group')}
                    </Button>
                </Form>

                <Form
                    action={url}
                    method="patch"
                    options={{ preserveScroll: true }}
                    className="flex max-w-xl flex-col gap-4"
                >
                    <Heading size="lg" level={2}>
                        {t('Settings')}
                    </Heading>
                    <Input name="name" label={t('Name')} defaultValue={group.name} maxLength={255} required />
                    <Button type="submit" className="self-start">
                        {t('Save name')}
                    </Button>
                </Form>

                <Modal
                    trigger={
                        <Button variant="danger" className="self-start">
                            {t('Delete the group')}
                        </Button>
                    }
                    aria-label={t('Delete the group')}
                    className="w-full max-w-lg"
                >
                    <Form action={url} method="delete" className="flex flex-col gap-6">
                        <div className="flex flex-col gap-2">
                            <Heading size="lg" level={2}>
                                {t('Delete the group?')}
                            </Heading>
                            <Text>
                                {t(
                                    'Its people lose what they can open only through the group. Their accounts stay. You cannot undo this.',
                                )}
                            </Text>
                        </div>
                        <div className="flex flex-wrap justify-end gap-3">
                            <Modal.Close>
                                <Button variant="ghost">{t('Cancel')}</Button>
                            </Modal.Close>
                            <Button type="submit" variant="danger">
                                {t('Delete for good')}
                            </Button>
                        </div>
                    </Form>
                </Modal>
            </div>
        </AdminLayout>
    );
}
