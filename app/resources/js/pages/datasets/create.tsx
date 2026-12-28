import { Button, Checkbox, Heading, Input, Link, Radio, Text, Textarea } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';
import { useState } from 'react';

import { rich, t } from '@/lib/i18n';
import LicenceField from '@/components/LicenceField';
import PhotoLicence from '@/components/PhotoLicence';
import AppLayout from '@/layouts/AppLayout';

export default function Create({ photo_licences }: { photo_licences: string[] }) {
    const [kind, setKind] = useState('data');

    return (
        <AppLayout>
            <Head title={t('New dataset')} />

            <div className="max-w-xl">
                <Heading size="xl" level={1}>
                    {t('New dataset')}
                </Heading>
                <Text className="mt-2">
                    {kind === 'images'
                        ? t('Only you can see it until you share it. Others then see each photo once it is checked.')
                        : t('Only you can see it until you share it.')}{' '}
                    {t('You add the file in the next step.')}
                </Text>
                <Text className="mt-2">
                    {rich('Is it on Zenodo already? :link.', {
                        link: <Link href="/imports/zenodo">{t('Import it from there')}</Link>,
                    })}
                </Text>

                <Form action="/datasets" method="post" className="mt-6 flex flex-col gap-6">
                    <Radio.Group
                        name="kind"
                        label={t('What do you want to add?')}
                        variant="cards"
                        value={kind}
                        onValueChange={setKind}
                        className="max-sm:flex-col"
                    >
                        <Radio
                            value="data"
                            label={t('Map data')}
                            description={t('Such as a GeoTIFF, GeoPackage or CSV file')}
                        />
                        <Radio value="images" label={t('Photos')} description={t('A zip archive of JPEG photos')} />
                    </Radio.Group>
                    <Input name="title" label={t('Title')} maxLength={255} required />
                    <Textarea
                        name="description"
                        label={t('Description')}
                        badge={t('Optional')}
                        maxLength={10000}
                        rows={4}
                    />
                    {kind === 'images' ? (
                        <>
                            <PhotoLicence choices={photo_licences} />
                            <Checkbox
                                name="rights_confirmed"
                                label={t('I may upload these photos')}
                                description={t('I took them myself, or whoever has the rights allows it.')}
                                required
                            />
                        </>
                    ) : (
                        <LicenceField />
                    )}

                    <div className="flex gap-3">
                        <Button type="submit" variant="primary">
                            {t('Create dataset')}
                        </Button>
                        <Button href="/datasets" variant="ghost">
                            {t('Cancel')}
                        </Button>
                    </div>
                </Form>
            </div>
        </AppLayout>
    );
}
