import { Button, Checkbox, Heading, Input, Link, Radio, Text, Textarea } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';
import { useState } from 'react';

import PhotoLicence from '@/components/PhotoLicence';
import AppLayout from '@/layouts/AppLayout';

export default function Create({ photo_licences }: { photo_licences: string[] }) {
    const [kind, setKind] = useState('data');

    return (
        <AppLayout>
            <Head title="New dataset" />

            <div className="max-w-xl">
                <Heading size="xl" level={1}>
                    New dataset
                </Heading>
                <Text className="mt-2">
                    {kind === 'images'
                        ? 'Only you can see it. Sharing photos is not possible yet.'
                        : 'Only you can see it until you share it.'}{' '}
                    You add the file in the next step.
                </Text>
                <Text className="mt-2">
                    Is it on Zenodo already? <Link href="/imports/zenodo">Import it from there</Link>.
                </Text>

                <Form action="/datasets" method="post" className="mt-6 flex flex-col gap-6">
                    <Radio.Group
                        name="kind"
                        label="What do you want to add?"
                        variant="cards"
                        value={kind}
                        onValueChange={setKind}
                        className="max-sm:flex-col"
                    >
                        <Radio value="data" label="Map data" description="Such as a GeoTIFF, GeoPackage or CSV file" />
                        <Radio value="images" label="Photos" description="A zip archive of JPEG photos" />
                    </Radio.Group>
                    <Input name="title" label="Title" maxLength={255} required />
                    <Textarea name="description" label="Description" badge="Optional" maxLength={10000} rows={4} />
                    {kind === 'images' ? (
                        <>
                            <PhotoLicence choices={photo_licences} />
                            <Checkbox
                                name="rights_confirmed"
                                label="I may upload these photos"
                                description="I took them myself, or whoever has the rights allows it."
                                required
                            />
                        </>
                    ) : (
                        <Input
                            name="licence"
                            label="Licence"
                            description="Under which terms others may use the data, such as CC BY 4.0."
                            maxLength={255}
                            required
                        />
                    )}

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
