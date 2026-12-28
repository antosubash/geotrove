import { Badge, Button, Heading, Input, Modal, Table, Text } from '@fluxui-dev/react';
import type { PaginationProps } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import { scrollsByKeyboard } from '@/lib/scrolls-by-keyboard';
import Person from '@/components/Person';
import AdminLayout from '@/layouts/AdminLayout';
import { datasets } from '@/lib/counted';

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
                            ? 'No dataset is open to this group yet.'
                            : `${datasets(reaches)} ${reaches === 1 ? 'is' : 'are'} open to this group.`}{' '}
                        The owner of a dataset that is open to the group sees each change you make here and, when
                        someone in the group opens it, who added them.
                    </Text>
                </div>

                {members.total === 0 ? (
                    <Text>Nobody is in this group.</Text>
                ) : (
                    <Table ref={scrollsByKeyboard} paginate={members}>
                        <Table.Columns>
                            <Table.Column>Person</Table.Column>
                            <Table.Column align="end" className="relative">
                                <span className="sr-only">Action</span>
                            </Table.Column>
                        </Table.Columns>
                        <Table.Rows>
                            {members.data.map((member) => (
                                <Table.Row key={member.id}>
                                    <Table.Cell>
                                        <Person name={member.name} email={member.email}>
                                            {member.is_self && <Badge size="sm">You</Badge>}
                                            {member.is_disabled && (
                                                <Badge size="sm" color="red">
                                                    Disabled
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
                                                aria-label={`Remove ${member.name} from the group`}
                                            >
                                                Remove
                                            </Button>
                                        </Form>
                                    </Table.Cell>
                                </Table.Row>
                            ))}
                        </Table.Rows>
                    </Table>
                )}

                <Form
                    action={`${url}/members`}
                    method="post"
                    options={{ preserveScroll: true }}
                    resetOnSuccess
                    className="flex max-w-xl flex-col gap-4"
                >
                    <Heading size="lg" level={2}>
                        Add a person
                    </Heading>
                    <Input
                        name="email"
                        type="email"
                        label="Email address"
                        description={
                            reaches === 0
                                ? 'They can open what is shared with the group later.'
                                : `This opens ${datasets(reaches)} to them at once, and what is shared with the group later.`
                        }
                        maxLength={255}
                        required
                    />
                    <Button type="submit" variant="primary" className="self-start">
                        Add to the group
                    </Button>
                </Form>

                <Form
                    action={url}
                    method="patch"
                    options={{ preserveScroll: true }}
                    className="flex max-w-xl flex-col gap-4"
                >
                    <Heading size="lg" level={2}>
                        Settings
                    </Heading>
                    <Input name="name" label="Name" defaultValue={group.name} maxLength={255} required />
                    <Button type="submit" className="self-start">
                        Save name
                    </Button>
                </Form>

                <Modal
                    trigger={
                        <Button variant="danger" className="self-start">
                            Delete the group
                        </Button>
                    }
                    aria-label="Delete the group"
                    className="w-full max-w-lg"
                >
                    <Form action={url} method="delete" className="flex flex-col gap-6">
                        <div className="flex flex-col gap-2">
                            <Heading size="lg" level={2}>
                                Delete the group?
                            </Heading>
                            <Text>
                                Its people lose what they can open only through the group. Their accounts stay. You
                                cannot undo this.
                            </Text>
                        </div>
                        <div className="flex flex-wrap justify-end gap-3">
                            <Modal.Close>
                                <Button variant="ghost">Cancel</Button>
                            </Modal.Close>
                            <Button type="submit" variant="danger">
                                Delete for good
                            </Button>
                        </div>
                    </Form>
                </Modal>
            </div>
        </AdminLayout>
    );
}
