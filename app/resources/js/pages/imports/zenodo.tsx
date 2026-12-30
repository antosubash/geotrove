import { Badge, Button, Callout, Card, Heading, Input, Link, Radio, Text } from '@/components/ui';
import { Form, Head } from '@inertiajs/react';

import { t } from '@/lib/i18n';
import StorageUse, { type Storage } from '@/components/StorageUse';
import AppLayout from '@/layouts/AppLayout';

interface RecordFile {
    name: string;
    size: string;
    /** The other files of a shapefile, which are zipped with this one. */
    with: string[] | null;
    use: 'map' | 'part' | 'attachment' | 'too_large';
}

interface ZenodoRecord {
    id: number;
    title: string;
    authors: string[];
    licence: string | null;
    url: string;
    files: RecordFile[];
}

interface Props {
    /** What was typed into the search field. */
    typed: string | null;
    record: ZenodoRecord | null;
    error: string | null;
    /** Why the files of the record do not fit into the person's storage, if they do not. */
    no_room: string | null;
    storage: Storage;
    max_size: string;
}

/** An address reads the same in every language. */
const ADDRESS_OF_A_RECORD = 'https://zenodo.org/records/…';

export default function Zenodo({ typed, record, error, no_room, storage, max_size }: Props) {
    return (
        <AppLayout>
            <Head title={t('Import from Zenodo')} />

            <div className="flex max-w-xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Import from Zenodo')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'This copies a public record with its details and files. Only you can see the dataset until you share it.',
                        )}
                    </Text>
                    <Text className="mt-2">
                        <StorageUse storage={storage} />
                    </Text>
                </div>

                <Form action="/imports/zenodo" method="get" disableWhileProcessing className="flex flex-col gap-4">
                    <Input
                        name="record"
                        label={t('Address or DOI of the record')}
                        placeholder={ADDRESS_OF_A_RECORD}
                        defaultValue={typed ?? ''}
                        required
                    />
                    <Button type="submit" variant={record ? 'outline' : 'primary'} className="self-start">
                        {t('Find record')}
                    </Button>
                </Form>

                {error && <Callout variant="danger" heading={error} />}
                {record && <Found key={record.id} record={record} maxSize={max_size} noRoom={no_room} />}
            </div>
        </AppLayout>
    );
}

function Found({ record, maxSize, noRoom }: { record: ZenodoRecord; maxSize: string; noRoom: string | null }) {
    const maps = record.files.filter((file) => file.use === 'map');
    const attachments = record.files.filter((file) => file.use === 'attachment');
    const tooLarge = record.files.filter((file) => file.use === 'too_large');

    return (
        <Card className="flex flex-col gap-6">
            <div>
                <Heading level={2} size="lg" className="wrap-anywhere">
                    {record.title}
                </Heading>
                <Text className="mt-1 wrap-anywhere">{record.authors.join('; ')}</Text>
                <Text className="mt-1 wrap-anywhere">
                    {record.licence ?? t('No licence given')} · <Link href={record.url}>{record.url}</Link>
                </Text>
            </div>

            {maps.length === 0 ? (
                <Callout variant="warning" heading={t('This record has no data file')}>
                    <Text>
                        {t(
                            'An import needs a GeoTIFF, NetCDF, GeoPackage, zipped Shapefile, GeoParquet, GeoJSON, CSV, Excel (.xlsx) or OpenDocument (.ods) file of at most :size.',
                            { size: maxSize },
                        )}
                    </Text>
                </Callout>
            ) : (
                <Form
                    action="/imports/zenodo"
                    method="post"
                    transform={(data) => ({ ...data, record: record.id })}
                    disableWhileProcessing
                    className="flex flex-col gap-6"
                >
                    {({ errors }) => (
                        <>
                            <Radio.Group
                                name="file"
                                label={t('Data file')}
                                description={t('All other files up to the size limit become attachments.')}
                                defaultValue={maps[0].name}
                            >
                                {maps.map((file) => (
                                    <Radio
                                        key={file.name}
                                        value={file.name}
                                        label={`${file.name} · ${file.size}`}
                                        description={
                                            file.with
                                                ? t('Zipped with :files', { files: file.with.join(', ') })
                                                : undefined
                                        }
                                    />
                                ))}
                            </Radio.Group>

                            <Files heading={t('Attachments')} files={attachments} />
                            <Files heading={t('Not imported, larger than :size', { size: maxSize })} files={tooLarge} />

                            {(noRoom ?? errors.file) && <Callout variant="danger" heading={noRoom ?? errors.file} />}
                            {errors.record && <Callout variant="danger" heading={errors.record} />}
                            <Button type="submit" variant="primary" disabled={noRoom !== null} className="self-start">
                                {t('Import')}
                            </Button>
                        </>
                    )}
                </Form>
            )}
        </Card>
    );
}

function Files({ heading, files }: { heading: string; files: RecordFile[] }) {
    if (files.length === 0) {
        return null;
    }

    return (
        <div>
            <Heading level={3}>
                {heading} <Badge size="sm">{files.length}</Badge>
            </Heading>
            <ul className="mt-2 flex flex-col gap-1">
                {files.map((file) => (
                    <li key={file.name}>
                        <Text className="wrap-anywhere">
                            {file.name} · {file.size}
                        </Text>
                    </li>
                ))}
            </ul>
        </div>
    );
}
