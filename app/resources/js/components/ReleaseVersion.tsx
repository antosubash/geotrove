import { Button, Callout, Heading, Modal, Text } from '@fluxui-dev/react';
import { Form } from '@inertiajs/react';
import { useState } from 'react';

import { Contents, WHOLE_FILE, type OpenVersion } from '@/components/WhatOpens';
import type { Version } from '@/lib/version';
import { t } from '@/lib/i18n';

interface Props {
    version: Version;
    contents: OpenVersion;
    /** A newer version is released already, and stays the one that people see first. */
    isOlder: boolean;
    /** Only the owner can. */
    canWithdraw: boolean;
}

/** Says that nobody else sees this version yet, and releases it after showing what that opens. */
export default function ReleaseVersion({ version, contents, isOlder, canWithdraw }: Props) {
    const [isOpen, setIsOpen] = useState(false);

    return (
        <Callout variant="warning" heading={t('Version :number is not released yet', { number: version.number })}>
            <Text>
                {t('Only people who can edit the dataset see it. Check the map and the file, then release it.')}
            </Text>
            <Modal
                open={isOpen}
                onOpenChange={setIsOpen}
                trigger={
                    <Button variant="primary" size="sm" className="self-start">
                        {t('Release')}
                    </Button>
                }
                aria-label={t('Release version :number', { number: version.number })}
                className="w-full max-w-lg"
            >
                <Form
                    action={`/versions/${contents.id}/release`}
                    method="post"
                    options={{ preserveScroll: true }}
                    onSuccess={() => setIsOpen(false)}
                    className="flex flex-col gap-6"
                >
                    <div className="flex flex-col gap-2">
                        <Heading size="lg" level={2}>
                            {t('Release version :number?', { number: version.number })}
                        </Heading>
                        <Text>
                            {t('Everyone who can see the dataset can then open and download this.')}{' '}
                            {canWithdraw
                                ? t('You can withdraw it later, but copies that people have downloaded stay with them.')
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
                        {version.change_note && <Row name={t('What has changed')}>{version.change_note}</Row>}
                    </dl>
                    <div className="flex flex-col gap-2">
                        {contents.unread && <Text>{t('It is not known which columns the file has.')}</Text>}
                        <Contents version={contents} />
                        <Text>
                            {t('The download is the file as it was uploaded.')} {t(WHOLE_FILE)}
                        </Text>
                    </div>
                    <div className="flex flex-wrap justify-end gap-3">
                        <Modal.Close>
                            <Button variant="ghost">{t('Cancel')}</Button>
                        </Modal.Close>
                        <Button type="submit" variant="primary">
                            {t('Release version :number', { number: version.number })}
                        </Button>
                    </div>
                </Form>
            </Modal>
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
