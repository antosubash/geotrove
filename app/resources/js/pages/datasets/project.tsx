import { Button, Callout, Checkbox, Heading, Input, Link, Radio, Select, Text } from '@fluxui-dev/react';
import { Head, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';

import Offer from '@/components/Offer';
import ReviewState from '@/components/ReviewState';
import SendForReview from '@/components/SendForReview';
import Status from '@/components/Status';
import WhatOpens, { type Opening, PhotosThatOpen } from '@/components/WhatOpens';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { dateField, startOfDay, tomorrow } from '@/lib/end-of-day';
import {
    type Agreed,
    dateAfter,
    entersPublic,
    levels,
    needsConfirmation,
    offersDate,
    offersFinding,
    reachesEveryone,
    setsDate,
    STAYS,
} from '@/lib/openness';
import type { AgreedAccess, ProjectAccess } from '@/lib/project';
import { rich, t } from '@/lib/i18n';
import type { Review } from '@/lib/reviews';

interface Project {
    id: string;
    name: string;
    access: ProjectAccess;
}

interface Props {
    dataset: {
        id: string;
        title: string;
        agreed_access: AgreedAccess | null;
        public_from: string | null;
        /** Everyone may find it who may not open it. */
        on_request: boolean;
        /** What people have to accept who ask for access. */
        terms: string | null;
        is_in_project: boolean;
        is_in_public_project: boolean;
        /** Someone has approved what everyone gets. */
        is_reviewed: boolean;
    };
    /** Its project, if the owner of the dataset may still open that. */
    project: Project | null;
    /** Those that they may put it into. */
    projects: Project[];
    may_open_further: boolean;
    opening: Opening;
    /** The group that looks at what goes to everyone, if there is one. */
    reviewers: string | null;
    /** What waits there now, also a version, or else what was last sent about this. */
    review: Review | null;
}

/** Starts again after each change, so that the form shows what is stored. */
export default function DatasetProject(props: Props) {
    const { dataset, project } = props;

    return (
        <AppLayout>
            <Head title={t('Project and access of :title', { title: dataset.title })} />
            <ProjectForm
                key={`${project?.id} ${dataset.is_in_project} ${dataset.agreed_access} ${dataset.public_from} ${dataset.on_request} ${dataset.terms} ${props.review?.id}`}
                {...props}
            />
        </AppLayout>
    );
}

function ProjectForm({ dataset, project, projects, may_open_further, opening, reviewers, review }: Props) {
    const { status } = usePage().props;
    const now = {
        project: !dataset.is_in_project ? '' : may_open_further && project ? project.id : STAYS,
        agreed: dataset.agreed_access ?? ('' as const),
        date: dateField(dataset.public_from),
        mayOpenFurther: may_open_further,
    };
    const form = useForm({
        project: now.project,
        agreed_access: now.agreed as Agreed,
        public_from: now.date,
        on_request: dataset.on_request,
        terms: dataset.terms ?? '',
        confirmed: false,
        again: false,
        review_note: '',
    });
    const { data } = form;
    // Also of `review`, which is no field.
    const errors: Partial<Record<string, string>> = form.errors;

    const offered = levels(data.project, now);
    const chosen = projects.find(({ id }) => id === data.project) ?? (data.project === STAYS ? project : null);
    const hasDate = offersDate(data.project, data.agreed_access, now);
    // Someone who may not open the dataset further can still take the date away.
    const isOnlyKept = !hasDate && data.project === now.project && data.agreed_access !== 'public' && now.date !== '';
    const date = hasDate || isOnlyKept ? data.public_from : '';
    const isNarrowed = data.project !== '' && chosen?.access !== 'public';
    const isDated = setsDate(data.project, data.agreed_access, date, now);
    const toStaff = data.agreed_access === 'internal' && !isDated;
    const { photos } = opening;
    const hasOffer = offersFinding(data.project, data.agreed_access, dataset.on_request, now);
    const isOffered = hasOffer && data.on_request;
    const isNewOffer = isOffered && (!dataset.on_request || data.project !== now.project);
    const isForEveryone = data.agreed_access === 'public' || date !== '' || isOffered;
    const isUnreviewed = reviewers !== null && isForEveryone && !dataset.is_reviewed;
    const isWaiting = review?.approved === null;
    const needsReview =
        reviewers !== null &&
        (reachesEveryone(data.agreed_access, date, isOffered, now, dataset.on_request) ||
            (isUnreviewed &&
                entersPublic(data.project, chosen?.access === 'public', now, dataset.is_in_public_project)));
    // What was agreed before anyone reviewed stays, but its project cannot be opened to everyone.
    const canSendAgain =
        isUnreviewed && !needsReview && !isWaiting && isNarrowed && data.project === now.project && !!project;
    const isSent = needsReview || (canSendAgain && data.again);
    const asks =
        needsConfirmation(data.project, data.agreed_access, date, now) ||
        (isSent && (data.agreed_access === 'public' || date !== ''));
    const blocked = opening.blocked ?? (toStaff ? null : opening.blocked_for_everyone);

    function choose(next: string) {
        const allowed = levels(next, now);
        // What was agreed for one project says nothing about another.
        const agreed = next === now.project ? now.agreed : '';
        form.setData({
            ...data,
            project: next,
            agreed_access: allowed.includes(agreed) ? agreed : '',
            public_from: next === now.project ? now.date : '',
            on_request: next === now.project && dataset.on_request,
            confirmed: false,
        });
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        form.transform(({ project: wanted, agreed_access, terms, confirmed, review_note }) => ({
            ...(wanted === STAYS ? {} : { project: wanted }),
            agreed_access,
            on_request: isOffered,
            ...(isSent ? { review: true, review_note } : {}),
            // Not shown otherwise, so they stay as they are.
            ...(isOffered ? { terms } : {}),
            // The moment that is stored, if the day is the same: elsewhere, that day may start at another moment.
            public_from: date === now.date && date ? dataset.public_from : startOfDay(date),
            ...(asks ? { confirmed, versions: opening.versions.map(({ id }) => id) } : {}),
        }));
        form.patch(`/datasets/${dataset.id}/project`, {
            preserveScroll: true,
            // The list may have changed, and then it has to be checked again.
            onError: () => form.setData('confirmed', false),
        });
    }

    return (
        <form onSubmit={submit} className="flex max-w-xl flex-col gap-6">
            <div>
                <Heading size="xl" level={1}>
                    {t('Project and access')}
                </Heading>
                <Text className="mt-2 wrap-anywhere">{dataset.title}</Text>
            </div>
            <Status message={status} />
            {review && <ReviewState review={review} isOwner />}

            <Select
                label={t('Project')}
                description={t('Others see at most what you agree to here, whatever the owner of the project does.')}
                value={data.project}
                onValueChange={(next) => choose(String(next ?? ''))}
                error={errors.project}
            >
                <Select.Option value="">{t('No project')}</Select.Option>
                {now.project === STAYS && (
                    <Select.Option value={STAYS}>
                        {project?.name ?? t('A project that you cannot open now')}
                    </Select.Option>
                )}
                {projects.map(({ id, name }) => (
                    <Select.Option key={id} value={id}>
                        {name}
                    </Select.Option>
                ))}
            </Select>
            {projects.length === 0 && (
                <Text>
                    {rich('You can add datasets to :projects, and to those where you are a contributor.', {
                        projects: <Link href="/projects">{t('your own projects')}</Link>,
                    })}
                </Text>
            )}

            {data.project === '' && now.project !== '' && (
                <Callout
                    heading={photos ? t('The collection will be held back') : t('The dataset will be held back')}
                    text={t(
                        'Members of the project will no longer see it, and neither will staff or the public. You can open it again afterwards.',
                    )}
                />
            )}
            {data.project === STAYS && (
                <Callout
                    heading={t('You cannot open it further in this project')}
                    text={t('You may not put datasets there now. You can still close this one or take it out.')}
                />
            )}

            <Radio.Group
                label={t('Who may see it')}
                description={
                    photos
                        ? t('The people you share the collection with yourself always do.')
                        : t('The people you share the dataset with yourself always do.')
                }
                value={data.agreed_access}
                onValueChange={(next) =>
                    form.setData({
                        ...data,
                        agreed_access: next as Agreed,
                        public_from: dateAfter(data.project, next as Agreed, data.public_from, now),
                        confirmed: false,
                    })
                }
                error={errors.agreed_access}
            >
                {offered.includes('') && <Radio value="" label={t('Nobody else')} />}
                {offered.includes('shared') && (
                    <Radio
                        value="shared"
                        label={t('Members of the project')}
                        description={
                            chosen?.access === 'private' ? t('Once its owner opens the project to them.') : undefined
                        }
                    />
                )}
                {offered.includes('internal') && (
                    <Radio
                        value="internal"
                        label={t('All staff of the institute')}
                        description={
                            data.project !== '' && !chosen
                                ? // This person can no longer see how far the project is open.
                                  t('As far as its project allows.')
                                : isNarrowed && chosen?.access !== 'internal'
                                  ? t('As soon as the project is open to staff. Until then, at most its members.')
                                  : [
                                        data.project !== '' && t('And members of the project.'),
                                        photos
                                            ? t('Their AI assistants get no photos.')
                                            : t(
                                                  'Their AI assistants can read it only if you let assistants read this dataset.',
                                              ),
                                    ]
                                        .filter(Boolean)
                                        .join(' ')
                        }
                    />
                )}
                {offered.includes('public') && (
                    <Radio
                        value="public"
                        label={t('Everyone')}
                        description={
                            isNarrowed
                                ? t('As soon as the project is public. Until then, only those the project is open to.')
                                : photos
                                  ? t('Also people without an account. Copies that they save stay with them.')
                                  : t(
                                        'Also people without an account, and AI assistants. Copies that they download stay with them.',
                                    )
                        }
                    />
                )}
            </Radio.Group>

            {isOnlyKept && dataset.public_from && (
                <Checkbox
                    label={t('Make it public on :date', { date: day(dataset.public_from) })}
                    description={t('As far as its project allows. You can take this date away, but not change it.')}
                    checked={data.public_from !== ''}
                    onCheckedChange={(kept) => form.setData('public_from', kept ? now.date : '')}
                    // Closing it further ends the date too.
                    disabled={dateAfter(data.project, data.agreed_access, now.date, now) === ''}
                    error={errors.public_from}
                />
            )}
            {hasDate && (
                <Input
                    type="date"
                    label={t('Make it public on')}
                    badge={t('Optional')}
                    description={
                        isNarrowed
                            ? t('It opens by itself when that day starts, but only as far as its project allows.')
                            : t('Everyone can see it from the start of that day. It opens by itself.')
                    }
                    value={data.public_from}
                    // One that is stored may be today where this person is.
                    min={now.date && now.date < tomorrow() ? now.date : tomorrow()}
                    onChange={(event) => form.setData({ ...data, public_from: event.target.value, confirmed: false })}
                    error={errors.public_from}
                />
            )}

            {hasOffer && (
                <Offer
                    checked={isOffered}
                    onChange={(on_request) => form.setData('on_request', on_request)}
                    isNew={isNewOffer}
                    isNarrowed={isNarrowed}
                    opening={opening}
                    terms={data.terms}
                    onTerms={(terms) => form.setData('terms', terms)}
                    termsError={errors.terms}
                    error={errors.on_request}
                />
            )}

            {photos && data.agreed_access === 'shared' && <PhotosThatOpen photos={photos} to="members" />}
            {asks &&
                (blocked ? (
                    <Callout variant="warning" heading={t('This cannot be opened yet')} text={blocked} />
                ) : (
                    <>
                        {photos ? (
                            <PhotosThatOpen photos={photos} to={toStaff ? 'staff' : 'everyone'} />
                        ) : (
                            <WhatOpens versions={opening.versions} to={toStaff ? 'staff' : 'everyone'} />
                        )}
                        <Checkbox
                            label={
                                photos
                                    ? toStaff
                                        ? t('All staff may see these photos, and each one that is checked later')
                                        : t('Everyone may see these photos, and each one that is checked later')
                                    : toStaff
                                      ? t('I have checked this list, and all staff may see and download it')
                                      : t('I have checked this list, and everyone may see and download it')
                            }
                            checked={data.confirmed}
                            onCheckedChange={(confirmed) => form.setData('confirmed', confirmed)}
                            error={errors.confirmed}
                        />
                    </>
                ))}

            {canSendAgain && (
                <Checkbox
                    label={t('Have it reviewed as it is')}
                    description={t('Nobody has done that yet. Its project can be opened to everyone only afterwards.')}
                    checked={data.again}
                    onCheckedChange={(again) => form.setData({ ...data, again, confirmed: false })}
                />
            )}
            {isSent && reviewers && !isWaiting && (
                <SendForReview
                    group={reviewers}
                    isCollection={photos !== null}
                    value={data.review_note}
                    onChange={(note) => form.setData('review_note', note)}
                    error={errors.review}
                    noteError={errors.review_note}
                />
            )}
            {isWaiting &&
                (isSent ? (
                    <Text>{t('This dataset waits for a review already. Take that back first.')}</Text>
                ) : (
                    <Text>{t('If you save another choice here, the review ends.')}</Text>
                ))}
            {errors.review && !isSent && (
                <Text role="alert" className="text-red-600 dark:text-red-400">
                    {errors.review}
                </Text>
            )}

            <div className="flex flex-wrap gap-3">
                <Button
                    type="submit"
                    variant="primary"
                    disabled={
                        form.processing ||
                        (isSent && isWaiting) ||
                        (isNewOffer && opening.blocked !== null) ||
                        (asks && (blocked !== null || !data.confirmed))
                    }
                >
                    {isSent ? t('Send for review') : t('Save')}
                </Button>
                <Button href={`/datasets/${dataset.id}`} variant="ghost">
                    {photos ? t('Back to the collection') : t('Back to the dataset')}
                </Button>
            </div>
        </form>
    );
}
