import { Button, Callout, Checkbox, Heading, Link, Select, Text } from '@fluxui-dev/react';
import { Head, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

import Plain from '@/components/Plain';
import ReviewState from '@/components/ReviewState';
import SendForReview from '@/components/SendForReview';
import AppLayout from '@/layouts/AppLayout';
import { hiding } from '@/lib/hidden';
import { msg, rich, t } from '@/lib/i18n';
import { type PresentationKind, type Used, whyMissing } from '@/lib/presentation';
import type { ProjectAccess } from '@/lib/project';
import type { Review } from '@/lib/reviews';

interface Project {
    id: string;
    name: string;
    access: ProjectAccess;
    /** The places in `used` of what not all of its readers can open. */
    missing: number[];
}

interface Props {
    presentation: {
        id: string;
        kind: PresentationKind;
        title: string;
        revision: number;
        published_at: string | null;
    };
    /** Where it is published now, if the author may still open that. */
    project: { id: string; name: string } | null;
    projects: Project[];
    used: Used[];
    /** The whole content that would be published. */
    draft: unknown;
    /** The group of the institute that looks at what goes to everyone, if there is one. */
    reviewers: string | null;
    /** What the author has sent, and what became of it. */
    review: Review | null;
}

const readers: Record<ProjectAccess, string> = {
    private: msg('Only you will see it, because the project is private.'),
    shared: msg('The members of the project will see it, with your name.'),
    internal: msg('The members of the project and all staff of the institute will see it, with your name.'),
    public: msg('Everyone will see it, also people without an account, with your name.'),
};

export default function Publish({ presentation, project, projects, used, draft, reviewers, review }: Props) {
    const form = useForm({
        project: projects.some(({ id }) => id === project?.id) ? project!.id : '',
        confirmed: false,
        review_note: '',
    });
    const { data } = form;
    // Also of `revision`, which is no field.
    const errors: Partial<Record<string, string>> = form.errors;
    const chosen = projects.find(({ id }) => id === data.project);
    const needsReview = reviewers !== null && chosen?.access === 'public';
    const waits = review?.approved === null;

    function submit(event: FormEvent) {
        event.preventDefault();
        // The revision of this page, which a refused form brings up to date.
        form.transform((sent) => ({ ...sent, review: needsReview, revision: presentation.revision }));
        form.post(`/presentations/${presentation.id}/publish`, {
            preserveScroll: true,
            onError: () => form.setData('confirmed', false),
        });
    }

    return (
        <AppLayout>
            <Head title={t('Publish :title', { title: presentation.title })} />

            <form onSubmit={submit} className="flex max-w-xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Publish')}
                    </Heading>
                    <Text className="mt-2">
                        <Plain>{presentation.title}</Plain>
                    </Text>
                </div>

                <HiddenTexts draft={draft} />

                {presentation.published_at && (
                    <Text className="wrap-anywhere">
                        {project
                            ? rich(
                                  'It is published in :project now. The draft takes the place of what readers see. If you choose another project, it moves there.',
                                  {
                                      project: <Link href={`/projects/${project.id}`}>{project.name}</Link>,
                                  },
                              )
                            : t(
                                  'It is published in a project that you cannot open any more. If you publish it here, it is gone from there.',
                              )}
                    </Text>
                )}

                {review && review.approved !== true && <ReviewState review={review} isOwner />}

                {projects.length === 0 ? (
                    <Text>
                        {rich('You can publish in :projects, and in those where you are a contributor.', {
                            projects: <Link href="/projects">{t('your own projects')}</Link>,
                        })}
                    </Text>
                ) : (
                    <Select
                        label={t('Project')}
                        description={t('The project decides who can read it.')}
                        placeholder={t('Choose a project')}
                        value={data.project}
                        onValueChange={(next) => form.setData({ project: String(next ?? ''), confirmed: false })}
                        error={errors.project}
                    >
                        {projects.map(({ id, name }) => (
                            <Select.Option key={id} value={id}>
                                {name}
                            </Select.Option>
                        ))}
                    </Select>
                )}

                {chosen && (
                    <>
                        <Text variant="strong">{t(readers[chosen.access])}</Text>
                        <Missing parts={chosen.missing.flatMap((index) => used[index] ?? [])} />
                        <Checkbox
                            label={t('I have checked who can read it')}
                            checked={data.confirmed}
                            onCheckedChange={(confirmed) => form.setData('confirmed', confirmed)}
                            error={errors.confirmed}
                        />
                    </>
                )}

                {needsReview && !waits && (
                    <SendForReview
                        group={reviewers}
                        what="draft"
                        value={data.review_note}
                        onChange={(review_note) => form.setData('review_note', review_note)}
                        error={errors.review}
                        noteError={errors.review_note}
                    />
                )}
                {waits && chosen && (
                    <Text>
                        {needsReview
                            ? t('Take the review back before you send it again.')
                            : t('If you publish it here, the review ends.')}
                    </Text>
                )}

                {/* Near the button, because the top of the page can be out of sight on a phone. */}
                <div role="alert" className="empty:sr-only">
                    {(errors.revision ||
                        (errors.review && !(needsReview && !waits)) ||
                        (projects.length === 0 && errors.project)) && (
                        <Callout variant="warning" heading={errors.revision ?? errors.review ?? errors.project} />
                    )}
                </div>
                <div className="flex flex-wrap gap-3">
                    <Button
                        type="submit"
                        variant="primary"
                        disabled={form.processing || !chosen || (needsReview && waits) || !data.confirmed}
                    >
                        {needsReview ? t('Send for review') : t('Publish')}
                    </Button>
                    <Button href={`/presentations/${presentation.id}/edit`} variant="ghost">
                        {t('Back to the draft')}
                    </Button>
                </div>
            </form>
        </AppLayout>
    );
}

/** The editor shows these characters no more than readers would see them, and an assistant may have written them. */
function HiddenTexts({ draft }: { draft: unknown }) {
    const texts = hiding(draft);
    if (texts.length === 0) {
        return null;
    }

    return (
        <Callout variant="warning" heading={t('Some texts hold characters that are not visible')}>
            <ul className="flex flex-col gap-2">
                {texts.map((text, index) => (
                    <li key={index}>
                        <Plain>{text}</Plain>
                    </li>
                ))}
            </ul>
        </Callout>
    );
}

/** What some readers do not get. The page does not tell them, so the author has to know. */
function Missing({ parts }: { parts: Used[] }) {
    if (parts.length === 0) {
        return null;
    }

    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>
                {parts.some((part) => part.is_photo)
                    ? t('Not all of them will see all of this')
                    : t('Not all of them will see these datasets')}
            </Heading>
            <Text>
                {t(
                    'Publishing opens no dataset. Whoever cannot open one of these does not see what you made from it, and is not told that something is missing. Check that your texts do not give it away.',
                )}
            </Text>
            <ul className="flex flex-col gap-3">
                {parts.map((part, index) => (
                    <li key={index}>
                        {/* What the author called it, unless that is the name of the dataset. */}
                        {(part.is_photo
                            ? !part.dataset
                            : !part.dataset || part.titles.some((title) => title !== part.dataset?.title)) && (
                            <Text variant="strong">
                                <Plain>
                                    {part.titles.join(', ') || (part.is_photo ? t('Photos') : t('Without a title'))}
                                </Plain>
                            </Text>
                        )}
                        {part.dataset && (
                            <Text className="wrap-anywhere">
                                <Link href={`/datasets/${part.dataset.id}`}>{part.dataset.title}</Link>
                                {!part.is_photo && ` (${t('Version :number', { number: part.dataset.number })})`}
                            </Text>
                        )}
                        <Text>{t(whyMissing(part))}</Text>
                    </li>
                ))}
            </ul>
        </div>
    );
}
