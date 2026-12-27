import { Button, Heading, Input, Textarea } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import PhotoLicence from '@/components/PhotoLicence';
import AppLayout from '@/layouts/AppLayout';

interface Props {
    /** Only for a collection of photos. */
    photo_licences: string[] | null;
    dataset: {
        id: string;
        title: string;
        description: string;
        licence: string;
        keywords: string;
        authors: string;
        covers_from: string | null;
        covers_to: string | null;
        source_url: string | null;
        source_doi: string | null;
    };
}

export default function Edit({ dataset, photo_licences }: Props) {
    const url = `/datasets/${dataset.id}`;

    return (
        <AppLayout>
            <Head title={`Edit ${dataset.title}`} />

            <div className="max-w-xl">
                <Heading size="xl" level={1}>
                    Edit details
                </Heading>

                <Form action={url} method="patch" className="mt-6 flex flex-col gap-6">
                    <Input name="title" label="Title" defaultValue={dataset.title} maxLength={255} required />
                    <Textarea
                        name="description"
                        label="Description"
                        badge="Optional"
                        defaultValue={dataset.description}
                        maxLength={10000}
                        rows={4}
                    />
                    {photo_licences ? (
                        <PhotoLicence choices={photo_licences} defaultValue={dataset.licence} />
                    ) : (
                        <Input
                            name="licence"
                            label="Licence"
                            description="Under which terms others may use the data, such as CC BY 4.0."
                            defaultValue={dataset.licence}
                            maxLength={255}
                            required
                        />
                    )}
                    <Textarea
                        name="keywords"
                        label="Keywords"
                        badge="Optional"
                        description="One per line, at most 20."
                        defaultValue={dataset.keywords}
                        rows={3}
                    />
                    <Textarea
                        name="authors"
                        label="Authors"
                        badge="Optional"
                        description="One per line, at most 50."
                        defaultValue={dataset.authors}
                        rows={3}
                    />
                    <div className="grid gap-6 sm:grid-cols-2">
                        <Input
                            type="date"
                            name="covers_from"
                            label="Data covers from"
                            badge="Optional"
                            defaultValue={dataset.covers_from ?? ''}
                        />
                        <Input
                            type="date"
                            name="covers_to"
                            label="Data covers to"
                            badge="Optional"
                            defaultValue={dataset.covers_to ?? ''}
                        />
                    </div>
                    <Input
                        type="url"
                        name="source_url"
                        label="Source address"
                        badge="Optional"
                        description="Where the data comes from."
                        defaultValue={dataset.source_url ?? ''}
                        maxLength={2000}
                    />
                    <Input
                        name="source_doi"
                        label="DOI"
                        badge="Optional"
                        description="Of the data or the paper that describes it."
                        defaultValue={dataset.source_doi ?? ''}
                        maxLength={255}
                    />

                    <div className="flex gap-3">
                        <Button type="submit" variant="primary">
                            Save
                        </Button>
                        <Button href={url} variant="ghost">
                            Cancel
                        </Button>
                    </div>
                </Form>
            </div>
        </AppLayout>
    );
}
