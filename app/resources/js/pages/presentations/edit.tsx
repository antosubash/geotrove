import { Badge, Button, Heading, Modal, Text } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import TakeDown from '@/components/TakeDown';
import AppLayout from '@/layouts/AppLayout';
import { t } from '@/lib/i18n';
import { kindNames, type PresentationKind } from '@/lib/presentation';

interface Props {
    presentation: { id: string; kind: PresentationKind; published_at: string | null };
    content: { title: string; summary: string };
}

/** The draft, and what its author can do with it. */
export default function Edit({ presentation, content }: Props) {
    const { status } = usePage().props;
    const url = `/presentations/${presentation.id}`;

    return (
        <AppLayout>
            <Head title={content.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {content.title}
                    </Heading>
                    <div className="mt-2 flex flex-wrap items-center gap-2">
                        <Badge size="sm">{t(kindNames[presentation.kind])}</Badge>
                        <Text>
                            {presentation.published_at
                                ? t('Your draft. Readers see what you published last.')
                                : t('Your draft. Only you see it.')}
                        </Text>
                    </div>
                </div>
                {content.summary && <Text className="wrap-anywhere whitespace-pre-wrap">{content.summary}</Text>}

                <div className="flex flex-wrap gap-3">
                    <Button href={`${url}/publish`} variant="primary">
                        {t('Publish')}
                    </Button>
                    {presentation.published_at && (
                        <>
                            <Button href={url}>{t('See what is published')}</Button>
                            <TakeDown id={presentation.id} isAuthor />
                        </>
                    )}
                    <Modal
                        trigger={<Button variant="danger">{t('Delete')}</Button>}
                        aria-label={t('Delete the draft')}
                        className="w-full max-w-lg"
                    >
                        <Form action={url} method="delete" className="flex flex-col gap-6">
                            <div className="flex flex-col gap-2">
                                <Heading size="lg" level={2}>
                                    {t('Delete it?')}
                                </Heading>
                                <Text>
                                    {t(
                                        'The draft goes, and what is published of it. The datasets stay. You cannot undo this.',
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
            </div>
        </AppLayout>
    );
}
