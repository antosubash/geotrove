import { Button, Heading, Input, Text, Textarea } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import LicenceField from '@/components/LicenceField';
import PhotoLicence from '@/components/PhotoLicence';
import AppLayout from '@/layouts/AppLayout';
import { t } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';

interface Props {
    /** Only for a collection of photos. */
    photo_licences: string[] | null;
    can_change_licence: boolean;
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

export default function Edit({ dataset, photo_licences, can_change_licence }: Props) {
    const url = `/datasets/${dataset.id}`;

    return (
        <AppLayout>
            <Head title={t('Edit :title', { title: dataset.title })} />

            <div className="max-w-xl">
                <Heading size="xl" level={1}>
                    {t('Edit details')}
                </Heading>

                <Form action={url} method="patch" className="mt-6 flex flex-col gap-6">
                    <Input name="title" label={t('Title')} defaultValue={dataset.title} maxLength={255} required />
                    <Textarea
                        name="description"
                        label={t('Description')}
                        badge={t('Optional')}
                        defaultValue={dataset.description}
                        maxLength={10000}
                        rows={4}
                    />
                    {!can_change_licence ? (
                        <Text>
                            {t('Licence: :licence. Only the owner of a collection can change it.', {
                                licence: licenceName(dataset.licence),
                            })}
                        </Text>
                    ) : photo_licences ? (
                        <PhotoLicence choices={photo_licences} defaultValue={dataset.licence} />
                    ) : (
                        <LicenceField defaultValue={dataset.licence} />
                    )}
                    <Textarea
                        name="keywords"
                        label={t('Keywords')}
                        badge={t('Optional')}
                        description={t('One per line, at most 20.')}
                        defaultValue={dataset.keywords}
                        rows={3}
                    />
                    <Textarea
                        name="authors"
                        label={t('Authors')}
                        badge={t('Optional')}
                        description={t('One per line, at most 50.')}
                        defaultValue={dataset.authors}
                        rows={3}
                    />
                    <div className="grid gap-6 sm:grid-cols-2">
                        <Input
                            type="date"
                            name="covers_from"
                            label={t('Data covers from')}
                            badge={t('Optional')}
                            defaultValue={dataset.covers_from ?? ''}
                        />
                        <Input
                            type="date"
                            name="covers_to"
                            label={t('Data covers to')}
                            badge={t('Optional')}
                            defaultValue={dataset.covers_to ?? ''}
                        />
                    </div>
                    <Input
                        type="url"
                        name="source_url"
                        label={t('Source address')}
                        badge={t('Optional')}
                        description={t('Where the data comes from.')}
                        defaultValue={dataset.source_url ?? ''}
                        maxLength={2000}
                    />
                    <Input
                        name="source_doi"
                        label={t('DOI')}
                        badge={t('Optional')}
                        description={t('Of the data or the paper that describes it.')}
                        defaultValue={dataset.source_doi ?? ''}
                        maxLength={255}
                    />

                    <div className="flex gap-3">
                        <Button type="submit" variant="primary">
                            {t('Save')}
                        </Button>
                        <Button href={url} variant="ghost">
                            {t('Cancel')}
                        </Button>
                    </div>
                </Form>
            </div>
        </AppLayout>
    );
}
