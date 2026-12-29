import { Badge, Button, Card, Heading, Input, type PaginationProps, Radio, Text } from '@fluxui-dev/react';
import { Form, Head, Link, usePage } from '@inertiajs/react';

import PagesOfList from '@/components/PagesOfList';
import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { t } from '@/lib/i18n';
import { kindNames, type PresentationKind } from '@/lib/presentation';

interface Props {
    presentations: PaginationProps['paginator'] & {
        data: {
            id: string;
            kind: PresentationKind;
            title: string;
            updated_at: string;
            published_at: string | null;
        }[];
    };
}

export default function Index({ presentations }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('Maps, stories and dashboards')} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1}>
                        {t('Maps, stories and dashboards')}
                    </Heading>
                    <Text className="mt-2">
                        {t(
                            'Show datasets together. What you make here is a draft that only you see, until you publish it in a project.',
                        )}
                    </Text>
                </div>

                {presentations.data.length === 0 ? (
                    <Text>{t('You have not made one yet.')}</Text>
                ) : (
                    <div>
                        <ul className="flex flex-col gap-3">
                            {presentations.data.map((made) => (
                                <li key={made.id}>
                                    <Link href={`/presentations/${made.id}/edit`} className="block">
                                        <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                            <div className="flex items-start justify-between gap-4">
                                                <Heading className="min-w-0 wrap-anywhere">{made.title}</Heading>
                                                <Badge size="sm">{t(kindNames[made.kind])}</Badge>
                                            </div>
                                            <Text>
                                                {made.published_at ? t('Published') : t('Draft')} ·{' '}
                                                {t('Changed on :date', { date: day(made.updated_at) })}
                                            </Text>
                                        </Card>
                                    </Link>
                                </li>
                            ))}
                        </ul>
                        <PagesOfList of={presentations} />
                    </div>
                )}

                <Form action="/presentations" method="post" className="flex max-w-xl flex-col gap-4">
                    <Heading size="lg" level={2}>
                        {t('New draft')}
                    </Heading>
                    <Radio.Group name="kind" label={t('What do you want to make?')} defaultValue="map">
                        <Radio value="map" label={t('Map')} description={t('Several datasets on top of each other.')} />
                        <Radio
                            value="story"
                            label={t('Story')}
                            description={t('A text with sections, in which the map changes.')}
                        />
                        <Radio value="dashboard" label={t('Dashboard')} description={t('Numbers and charts.')} />
                    </Radio.Group>
                    <Input name="title" label={t('Title')} maxLength={255} required />
                    <Button type="submit" variant="primary" className="self-start">
                        {t('Create draft')}
                    </Button>
                </Form>
            </div>
        </AppLayout>
    );
}
