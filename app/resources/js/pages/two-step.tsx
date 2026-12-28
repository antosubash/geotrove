import { Button, Callout, Heading, Input, Link, Modal, Text } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';
import { useState } from 'react';

import Status from '@/components/Status';
import CopyField from '@/components/CopyField';
import AppLayout from '@/layouts/AppLayout';
import { t, tc } from '@/lib/i18n';

interface Setup {
    /** An SVG, or nothing if the address is too long for one. */
    qr_code: string | null;
    key: string;
    /** Opens an authenticator app on this device with the key filled in. */
    url: string;
}

interface Props {
    on: boolean;
    /** Whether this person can open no other page before they turn it on. */
    is_required: boolean;
    setup: Setup | null;
    codes_left: number | null;
    /** Only right after they were made. */
    new_codes: string[] | null;
    /** Where this person was going when they had to set it up. */
    wanted_page: string | null;
}

export default function TwoStep({ on, is_required, setup, codes_left, new_codes, wanted_page }: Props) {
    const { status } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('Two-step sign-in')} />

            <div className="flex max-w-xl flex-col gap-8">
                <div>
                    <Link href="/account">{t('Account')}</Link>
                    <Heading size="xl" level={1} className="mt-2">
                        {t('Two-step sign-in')}
                    </Heading>
                </div>
                <Status message={status} />

                {is_required && (
                    <Callout
                        variant="warning"
                        heading={t('You need two-step sign-in here')}
                        text={t(
                            'Set it up to go on. Until then you can open no other page, and your access tokens do not work.',
                        )}
                    />
                )}

                {on ? (
                    <>
                        {new_codes && <NewCodes codes={new_codes} wantedPage={wanted_page} />}
                        <On codesLeft={codes_left ?? 0} />
                    </>
                ) : setup ? (
                    <Confirm setup={setup} />
                ) : (
                    <Off />
                )}
            </div>
        </AppLayout>
    );
}

function Off() {
    return (
        <Form action="/account/two-step" method="post" className="flex flex-col gap-6">
            <Text>
                {t(
                    'With this on, logging in asks for your password and then for a code from an app on your phone. Someone who learns your password still cannot get in. You need an authenticator app, such as Aegis, Google Authenticator or 1Password.',
                )}
            </Text>
            <Button type="submit" variant="primary" className="self-start">
                {t('Set up two-step sign-in')}
            </Button>
        </Form>
    );
}

function Confirm({ setup }: { setup: Setup }) {
    return (
        <div className="flex flex-col gap-6">
            <Text>
                {setup.qr_code
                    ? t('Scan this picture with your authenticator app, or type the key into the app.')
                    : t('Enter this key in your authenticator app.')}
                {/* A phone or tablet cannot scan its own screen. */}
                <span className="pointer-fine:hidden">
                    {' '}
                    {t('If the app is on this device, use the button instead.')}
                </span>
            </Text>
            {setup.qr_code && (
                <img
                    src={`data:image/svg+xml,${encodeURIComponent(setup.qr_code)}`}
                    alt={t('QR code for your authenticator app')}
                    className="size-48 rounded-lg bg-white"
                />
            )}
            <Button render={<a href={setup.url} />} className="self-start pointer-fine:hidden">
                {t('Open in your authenticator app')}
            </Button>
            <CopyField key={setup.key} label={t('Key')} value={setup.key} />

            <Form action="/account/two-step/confirm" method="post" resetOnError className="flex flex-col gap-6">
                <Input
                    name="code"
                    label={t('Code')}
                    description={t('The 6 digits that the app shows now.')}
                    inputMode="numeric"
                    autoComplete="one-time-code"
                    required
                />
                <Button type="submit" variant="primary" className="self-start">
                    {t('Turn on two-step sign-in')}
                </Button>
            </Form>
            <Form action="/account/two-step" method="delete">
                <Button type="submit">{t('Cancel')}</Button>
            </Form>
        </div>
    );
}

function NewCodes({ codes, wantedPage }: { codes: string[]; wantedPage: string | null }) {
    return (
        <div className="flex flex-col gap-4">
            <div>
                <Heading size="lg" level={2}>
                    {t('Save your recovery codes')}
                </Heading>
                <Text className="mt-2">
                    {t(
                        'Each one logs you in once if you lose your phone. Keep them somewhere else than on that phone. They are shown only now.',
                    )}
                </Text>
            </div>
            <ul className="grid grid-cols-2 gap-2 rounded-lg bg-zinc-100 p-4 font-mono text-sm dark:bg-white/5">
                {codes.map((code) => (
                    <li key={code}>{code}</li>
                ))}
            </ul>
            <CopyField key={codes[0]} label={t('All codes')} value={codes.join(' ')} />
            {wantedPage && (
                // A plain link: it may lead to a download, which Inertia cannot open.
                <Button href={wantedPage} render={<a />} variant="primary" className="self-start">
                    {t('Continue to where you were going')}
                </Button>
            )}
        </div>
    );
}

function On({ codesLeft }: { codesLeft: number }) {
    return (
        <div className="flex flex-col gap-6">
            <Text>
                {t('Two-step sign-in is on. Logging in asks for a code from your authenticator app.')}{' '}
                {tc(codesLeft, 'You have :count unused recovery code.', 'You have :count unused recovery codes.')}
            </Text>
            <Text>{t('For a new phone, turn it off and set it up again there.')}</Text>
            <div className="flex flex-wrap gap-3">
                <Confirmed
                    button={t('Make new recovery codes')}
                    question={t('Make new recovery codes?')}
                    text={t('The old ones stop working.')}
                    action="/account/two-step/recovery-codes"
                    method="post"
                />
                <Confirmed
                    button={t('Turn off')}
                    question={t('Turn off two-step sign-in?')}
                    text={t('Then your password alone is enough to log in. All other browsers are signed out.')}
                    action="/account/two-step"
                    method="delete"
                />
            </div>
        </div>
    );
}

interface ConfirmedProps {
    button: string;
    question: string;
    text: string;
    action: string;
    method: 'post' | 'delete';
}

/** A button that asks before it acts. */
function Confirmed({ button, question, text, action, method }: ConfirmedProps) {
    const [isOpen, setIsOpen] = useState(false);

    return (
        <Modal
            open={isOpen}
            onOpenChange={setIsOpen}
            trigger={<Button>{button}</Button>}
            aria-label={question}
            className="w-full max-w-lg"
        >
            <Form action={action} method={method} onSuccess={() => setIsOpen(false)} className="flex flex-col gap-6">
                <div className="flex flex-col gap-2">
                    <Heading size="lg" level={2}>
                        {question}
                    </Heading>
                    <Text>{text}</Text>
                </div>
                <Button type="submit" variant="danger" className="self-start">
                    {button}
                </Button>
            </Form>
        </Modal>
    );
}
