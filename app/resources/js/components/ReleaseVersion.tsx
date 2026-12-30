import { Button, Callout, Heading, Modal, Text } from '@/components/ui';
import { Form } from '@inertiajs/react';
import { useState } from 'react';

import ReviewState from '@/components/ReviewState';
import SendForReview from '@/components/SendForReview';
import { Contents, WHOLE_FILE, type OpenVersion } from '@/components/WhatOpens';
import type { Review } from '@/lib/reviews';
import type { Version } from '@/lib/version';
import { t } from '@/lib/i18n';

interface Props {
    version: Version;
    contents: OpenVersion;
    /** A newer version is released already, and stays the one that people see first. */
    isOlder: boolean;
    /** Only they can withdraw it, or send it for a review. */
    isOwner: boolean;
    /** The group that has to look at it first, because everyone gets it. */
    reviewedBy: string | null;
    /** What became of that, if the owner has sent it. */
    review: Review | null;
}

/** Says that nobody else sees this version yet, and releases it after showing what that opens. */
export default function ReleaseVersion({ version, contents, isOlder, isOwner, reviewedBy, review }: Props) {
    const [isOpen, setIsOpen] = useState(false);

    // If nobody has to look at it any more, it can be released at once.
    if (reviewedBy && review?.approved === null) return <ReviewState review={review} isOwner={isOwner} />;

    return (
        <Callout variant="warning" heading={t('Version :number is not released yet', { number: version.number })}>
            <Text>
                {contents.has_map
                    ? t('Only people who can edit the dataset see it. Check the map and the file, then release it.')
                    : t('Only people who can edit the dataset see it. Check the table and the file, then release it.')}
            </Text>
            {review && <ReviewState review={review} isOwner={isOwner} />}
            {reviewedBy && !isOwner ? (
                <Text>
                    {t(
                        'Someone from “:group” has to look at it before everyone gets it. Only the owner can send it to them.',
                        {
                            group: reviewedBy,
                        },
                    )}
                </Text>
            ) : (
                <Modal
                    open={isOpen}
                    onOpenChange={setIsOpen}
                    trigger={
                        <Button variant="primary" size="sm" className="self-start">
                            {reviewedBy ? t('Send for review') : t('Release')}
                        </Button>
                    }
                    aria-label={t('Release version :number', { number: version.number })}
                >
                    <Form
                        action={`/versions/${contents.id}/release`}
                        method="post"
                        options={{ preserveScroll: true }}
                        transform={(data) => (reviewedBy ? { ...data, review: true } : data)}
                        onSuccess={() => setIsOpen(false)}
                        className="flex flex-col gap-6"
                    >
                        {({ errors }) => (
                            <>
                                <div className="flex flex-col gap-2">
                                    <Heading size="lg" level={2}>
                                        {t('Release version :number?', { number: version.number })}
                                    </Heading>
                                    <Text>
                                        {t('Everyone who can see the dataset can then open and download this.')}{' '}
                                        {isOwner
                                            ? t(
                                                  'You can withdraw it later, but copies that people have downloaded stay with them.',
                                              )
                                            : t(
                                                  'Only the owner of the dataset can withdraw it later, but copies that people have downloaded stay with them.',
                                              )}
                                        {isOlder && ` ${t('The newer version stays the one that people see first.')}`}
                                    </Text>
                                </div>
                                <dl className="flex flex-col gap-3 text-sm">
                                    <Row name={t('File')}>
                                        {contents.name} · {contents.size}
                                    </Row>
                                    {version.change_note && (
                                        <Row name={t('What has changed')}>{version.change_note}</Row>
                                    )}
                                </dl>
                                <div className="flex flex-col gap-2">
                                    {contents.unread && <Text>{t('It is not known which columns the file has.')}</Text>}
                                    <Contents version={contents} />
                                    <Text>
                                        {t('The download is the file as it was uploaded.')} {t(WHOLE_FILE)}
                                    </Text>
                                </div>
                                {reviewedBy && (
                                    <SendForReview
                                        group={reviewedBy}
                                        name="review_note"
                                        error={errors.review}
                                        noteError={errors.review_note}
                                    />
                                )}
                                <div className="flex flex-wrap justify-end gap-3">
                                    <Modal.Close>
                                        <Button variant="ghost">{t('Cancel')}</Button>
                                    </Modal.Close>
                                    <Button type="submit" variant="primary">
                                        {reviewedBy
                                            ? t('Send for review')
                                            : t('Release version :number', { number: version.number })}
                                    </Button>
                                </div>
                            </>
                        )}
                    </Form>
                </Modal>
            )}
        </Callout>
    );
}

function Row({ name, children }: { name: string; children: React.ReactNode }) {
    return (
        <div>
            <dt className="font-medium text-zinc-800 wrap-anywhere dark:text-white">{name}</dt>
            <dd className="whitespace-pre-line wrap-anywhere text-zinc-500 dark:text-white/70">{children}</dd>
        </div>
    );
}
