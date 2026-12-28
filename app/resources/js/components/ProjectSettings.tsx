import { Button, Heading, Input, Modal, Radio, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';

import type { ProjectAccess } from '@/lib/project';

interface Props {
    project: { id: string; name: string; access: ProjectAccess };
}

/** The name of a project, who can open it, and its end. Only its owner is given this. */
export default function ProjectSettings({ project }: Props) {
    const url = `/projects/${project.id}`;

    return (
        <section className="flex flex-col gap-4">
            <Heading size="lg" level={2}>
                Settings
            </Heading>
            <Form action={url} method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-4">
                <Input name="name" label="Name" defaultValue={project.name} maxLength={255} required />
                <Button type="submit" className="self-start">
                    Save name
                </Button>
            </Form>
            <Form action={url} method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-4">
                <Radio.Group
                    name="access"
                    label="Who can open the project"
                    description="It shows a dataset to no more people than the owner of that dataset agreed to."
                    defaultValue={project.access}
                >
                    <Radio value="private" label="Only you" description="Members lose what they saw through it." />
                    <Radio value="shared" label="Members" />
                    <Radio
                        value="internal"
                        label="Members and all staff"
                        description="Staff of the institute see its name, your name and the datasets in it that are open to them."
                    />
                    <Radio
                        value="public"
                        label="Everyone"
                        description="Also people without an account. They see its name, your name and the public datasets in it."
                    />
                </Radio.Group>
                <Button type="submit" className="self-start">
                    Save access
                </Button>
            </Form>

            <Modal
                trigger={
                    <Button variant="danger" className="self-start">
                        Delete the project
                    </Button>
                }
                aria-label="Delete the project"
                className="w-full max-w-lg"
            >
                <Form action={url} method="delete" className="flex flex-col gap-6">
                    <div className="flex flex-col gap-2">
                        <Heading size="lg" level={2}>
                            Delete the project?
                        </Heading>
                        <Text>
                            Its datasets stay with their owners. Nobody sees them through the project any more, and
                            their owners get an email. You cannot undo this.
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
        </section>
    );
}
