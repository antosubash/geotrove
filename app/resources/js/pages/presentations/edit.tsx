import { Badge, Button, Heading, Modal, Text } from '@fluxui-dev/react';
import { Form, usePage } from '@inertiajs/react';

import DashboardEditor from '@/components/DashboardEditor';
import DraftReview from '@/components/DraftReview';
import MapEditor from '@/components/MapEditor';
import type { Collection, PhotoChoices } from '@/components/PhotoChooser';
import StoryEditor from '@/components/StoryEditor';
import Status from '@/components/Status';
import TakeDown from '@/components/TakeDown';
import AppLayout from '@/layouts/AppLayout';
import type { TableLayer } from '@/lib/chart-editor';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import type { Draft, Offer } from '@/lib/map-draft';
import { kindNames, type PresentationKind, type Source, type PhotoAbout } from '@/lib/presentation';
import type { Review } from '@/lib/reviews';

interface Props {
    presentation: { id: string; kind: PresentationKind; revision: number; published_at: string | null };
    content: Draft;
    /** The datasets of the draft that the author may open. */
    sources: Source[];
    maps: Record<string, MapVersion>;
    /** The tables that a chart can ask about, by version. */
    tables: Record<string, TableLayer[]>;
    /** By layer. */
    newer: Record<string, Offer>;
    choices?: Source[];
    /** What is said under each photo of the draft. */
    photos: Record<string, PhotoAbout>;
    collections?: Collection[];
    photo_choices?: PhotoChoices | null;
    /** Only those with rows, for a new chart. */
    table_choices?: Source[];
    /** What the author has sent for a review, and what became of it. */
    review: Review | null;
}

/** The draft, and what its author can do with it. */
export default function Edit(props: Props) {
    const { presentation, content, sources, maps, tables, newer, choices, table_choices, review } = props;
    const { status } = usePage().props;
    const url = `/presentations/${presentation.id}`;
    const isMap = presentation.kind === 'map';
    const isStory = presentation.kind === 'story';

    const heading = (
        <div>
            {/* Each editor has the title in a field, and the head with it. */}
            <Heading size="xl" level={1} className="wrap-anywhere">
                {isMap ? t('Your map') : isStory ? t('Your story') : t('Your dashboard')}
            </Heading>
            <div className="mt-2 flex flex-wrap items-center gap-2">
                <Badge size="sm">{t(kindNames[presentation.kind])}</Badge>
                <Text>
                    {presentation.published_at
                        ? t('Your draft. Readers see what you published last.')
                        : review
                          ? t('Your draft. It is not published.')
                          : t('Your draft. Only you see it.')}
                </Text>
            </div>
        </div>
    );

    /** Publishing waits until the server has all of the draft. */
    const actions = (saved: boolean) => (
        <>
            {review && <DraftReview review={review} />}
            <div className="flex flex-wrap gap-3">
                {saved ? (
                    <Button href={`${url}/publish`} variant="primary">
                        {t('Publish')}
                    </Button>
                ) : (
                    <Button variant="primary" disabled>
                        {t('Publish')}
                    </Button>
                )}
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
        </>
    );

    return (
        <AppLayout>
            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                {isMap ? (
                    <MapEditor
                        // Another draft starts afresh.
                        key={presentation.id}
                        id={presentation.id}
                        revision={presentation.revision}
                        content={content}
                        sources={sources}
                        maps={maps}
                        newer={newer}
                        choices={choices}
                        heading={heading}
                        actions={actions}
                    />
                ) : isStory ? (
                    <StoryEditor
                        tableChoices={table_choices}
                        key={presentation.id}
                        id={presentation.id}
                        revision={presentation.revision}
                        content={content}
                        sources={sources}
                        maps={maps}
                        tables={tables}
                        choices={choices}
                        photos={props.photos}
                        collections={props.collections}
                        photoChoices={props.photo_choices}
                        heading={heading}
                        actions={actions}
                    />
                ) : (
                    <DashboardEditor
                        key={presentation.id}
                        id={presentation.id}
                        revision={presentation.revision}
                        content={content}
                        sources={sources}
                        maps={maps}
                        choices={choices}
                        tables={tables}
                        tableChoices={table_choices}
                        heading={heading}
                        actions={actions}
                    />
                )}
            </div>
        </AppLayout>
    );
}
