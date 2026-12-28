import { Button, Heading, Input, Link, Modal, Radio, Text, Textarea } from '@fluxui-dev/react';
import { FlagIcon } from '@fluxui-dev/react/icons';
import { Form, usePage } from '@inertiajs/react';
import { useRef, useState } from 'react';

import Status from '@/components/Status';
import { t } from '@/lib/i18n';
import { type Reason, type ReportForm, reasonNames, reasons } from '@/lib/reports';

interface Props {
    photo: { id: string; name: string };
    form: ReportForm;
    /** Runs once the person has closed the dialog after a report. The photo may be hidden by then. */
    onReported: () => void;
    /** Gets the focus afterwards, because the button can be gone with the photo. */
    focusAfter: () => HTMLElement | null | undefined;
}

/** Tells those who check a collection that something is wrong with a photo. */
export default function ReportPhoto({ photo, form, onReported, focusAfter }: Props) {
    const [isOpen, setIsOpen] = useState(false);
    const [reason, setReason] = useState<Reason>();
    const isSent = useRef(false);
    const [hasSent, setHasSent] = useState(false);
    const { status } = usePage().props;

    return (
        <Modal
            open={isOpen}
            onOpenChange={(open) => {
                setIsOpen(open);
                if (open) {
                    setReason(undefined);
                    setHasSent(false);
                    isSent.current = false;
                } else if (isSent.current) onReported();
            }}
            trigger={
                <Button
                    size="sm"
                    variant="ghost"
                    icon={FlagIcon}
                    aria-label={t('Report :photo', { photo: photo.name })}
                >
                    {t('Report')}
                </Button>
            }
            finalFocus={() => {
                const next = isSent.current ? focusAfter() : null;
                next?.focus({ preventScroll: true });
                return !next;
            }}
            aria-label={t('Report this photo')}
            className="w-full max-w-lg"
        >
            {hasSent ? (
                // Room for the button that closes it.
                <div className="flex flex-col gap-6 pt-8">
                    <Status
                        message={t('Thank you. Your report is stored.')}
                        // Whether others still see it. Only the server knows that.
                        text={status ?? undefined}
                    />
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        {!form.as_guest && <Link href="/reports/mine">{t('See what you have reported')}</Link>}
                        <Modal.Close>
                            <Button className="ms-auto">{t('Close')}</Button>
                        </Modal.Close>
                    </div>
                </div>
            ) : (
                <Form
                    action={`/images/${photo.id}/reports`}
                    method="post"
                    // The photo may be hidden from now on, and with it this dialog. So the page changes when it is closed.
                    options={{ preserveScroll: true, preserveState: true, only: ['status'] }}
                    onSuccess={() => {
                        isSent.current = true;
                        setHasSent(true);
                    }}
                    className="flex flex-col gap-6"
                >
                    {({ errors, processing }) => (
                        <>
                            <div className="flex flex-col gap-2">
                                <Heading size="lg" level={2}>
                                    {t('Report this photo')}
                                </Heading>
                                <Text>
                                    {t(
                                        'The people who check this collection and the administrators read what you write. They do not learn who you are.',
                                    )}
                                </Text>
                            </div>
                            <Radio.Group
                                name="reason"
                                label={t('What is wrong?')}
                                value={reason ?? ''}
                                onValueChange={(value) => setReason(value as Reason)}
                                error={errors.reason}
                            >
                                {reasons.map((name) => (
                                    <Radio key={name} value={name} label={t(reasonNames[name])} />
                                ))}
                            </Radio.Group>
                            <Textarea
                                name="note"
                                label={t('Where is it, or what should be different? (optional)')}
                                rows={3}
                                maxLength={1000}
                                error={errors.note}
                            />
                            {form.asks_email && (
                                <Input
                                    type="email"
                                    name="email"
                                    autoComplete="email"
                                    label={t('Your email address (optional)')}
                                    description={t(
                                        'We write to you once, when someone has decided, and then remove it from the report. Those who read your report do not see it.',
                                    )}
                                    maxLength={255}
                                    error={errors.email}
                                />
                            )}
                            {form.contact && (
                                <div className="flex flex-col gap-1">
                                    <Text variant="strong">{t('You can also ask the institute')}</Text>
                                    <Text className="whitespace-pre-line wrap-anywhere">{form.contact}</Text>
                                </div>
                            )}
                            <div className="flex flex-wrap justify-end gap-3">
                                <Modal.Close>
                                    <Button variant="ghost">{t('Cancel')}</Button>
                                </Modal.Close>
                                <Button type="submit" variant="primary" disabled={processing || !reason}>
                                    {t('Send the report')}
                                </Button>
                            </div>
                        </>
                    )}
                </Form>
            )}
        </Modal>
    );
}
