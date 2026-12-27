import { Button, Heading, Input, Link, Text, Textarea } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AppLayout from '@/layouts/AppLayout';

export default function Create() {
    return (
        <AppLayout>
            <Head title="New dataset" />

            <div className="max-w-xl">
                <Heading size="xl" level={1}>
                    New dataset
                </Heading>
                <Text className="mt-2">Only you can see it until you share it. You add the file in the next step.</Text>
                <Text className="mt-2">
                    Is it on Zenodo already? <Link href="/imports/zenodo">Import it from there</Link>.
                </Text>

                <Form action="/datasets" method="post" className="mt-6 flex flex-col gap-6">
                    <Input name="title" label="Title" maxLength={255} required />
                    <Textarea name="description" label="Description" badge="Optional" maxLength={10000} rows={4} />
                    <Input
                        name="licence"
                        label="Licence"
                        description="Under which terms others may use the data, such as CC BY 4.0."
                        maxLength={255}
                        required
                    />

                    <div className="flex gap-3">
                        <Button type="submit" variant="primary">
                            Create dataset
                        </Button>
                        <Button href="/datasets" variant="ghost">
                            Cancel
                        </Button>
                    </div>
                </Form>
            </div>
        </AppLayout>
    );
}
