import { Button, Callout, Heading, Input, Link, Modal, Separator, Switch, Text } from '@fluxui-dev/react';
import { Form, Head, router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';
import { rich, t, tc } from '@/lib/i18n';

interface Props {
    /** The address that waits to be confirmed. */
    new_email: string | null;
    wants_emails: boolean;
    two_step: boolean;
    only_through_institute: boolean;
    owned: { datasets: number; projects: number };
    /** They have made maps, stories or dashboards. */
    has_presentations: boolean;
}

export default function Account({
    new_email,
    wants_emails,
    two_step,
    only_through_institute,
    owned,
    has_presentations,
}: Props) {
    const { status, errors, auth } = usePage().props;
    const user = auth.user;
    if (!user) {
        return null;
    }

    return (
        <AppLayout>
            <Head title={t('Account')} />

            <div className="flex max-w-xl flex-col gap-8">
                <Heading size="xl" level={1}>
                    {t('Account')}
                </Heading>
                <Status message={status} />
                {errors.link && <Callout variant="danger" heading={errors.link} />}

                {only_through_institute ? (
                    <FromInstitute name={user.name} email={user.email} />
                ) : (
                    <>
                        <Name name={user.name} />
                        <Separator />
                        <Email email={user.email} newEmail={new_email} />
                        <Separator />
                        <Password />
                        <Separator />
                        <TwoStep on={two_step} />
                    </>
                )}
                <Separator />
                <Emails wanted={wants_emails} />
                <Separator />
                <div className="flex flex-col items-start gap-3">
                    <Link href="/access-requests">{t('Requests for access')}</Link>
                    <Link href="/reports/mine">{t('Photos you have reported')}</Link>
                </div>
                <Separator />
                <Close owned={owned} hasPresentations={has_presentations} withPassword={!only_through_institute} />
            </div>
        </AppLayout>
    );
}

function FromInstitute({ name, email }: { name: string; email: string }) {
    return (
        <div className="flex flex-col gap-6">
            <Text>
                {t(
                    'You sign in with your institute account. Your name and email address came from there when you first signed in, and cannot be changed here. You have no password here, and any second step when you sign in is the institute’s own.',
                )}
            </Text>
            <Input label={t('Name')} value={name} readOnly />
            <Input label={t('Email address')} value={email} readOnly />
        </div>
    );
}

function Name({ name }: { name: string }) {
    return (
        <Form action="/account" method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-6">
            <Input name="name" label={t('Name')} autoComplete="name" defaultValue={name} maxLength={255} required />
            <Button type="submit" variant="primary" className="self-start">
                {t('Save name')}
            </Button>
        </Form>
    );
}

function Email({ email, newEmail }: { email: string; newEmail: string | null }) {
    return (
        <div className="flex flex-col gap-6">
            <div>
                <Heading size="lg" level={2}>
                    {t('Email address')}
                </Heading>
                <Text className="mt-2 wrap-anywhere">
                    {t(
                        'Your address is :email. A new one counts only after you open the link that we send to it. We also tell your old address.',
                        { email },
                    )}
                </Text>
            </div>

            {newEmail && (
                <Form action="/account/email" method="delete" options={{ preserveScroll: true }}>
                    <Callout
                        heading={
                            <span className="wrap-anywhere">
                                {t(':email is not confirmed yet', { email: newEmail })}
                            </span>
                        }
                        text={t(
                            'Open the link in the email within 60 minutes. For another link, enter the address again below.',
                        )}
                        actions={
                            <Button type="submit" size="sm">
                                {t('Keep my old address')}
                            </Button>
                        }
                    />
                </Form>
            )}

            <Form
                action="/account/email"
                method="put"
                errorBag="new_email"
                options={{ preserveScroll: true }}
                resetOnSuccess
                resetOnError={['current_password']}
                className="flex flex-col gap-6"
            >
                <Input name="email" type="email" label={t('New email address')} autoComplete="email" required />
                <Input
                    name="current_password"
                    type="password"
                    label={t('Current password')}
                    autoComplete="current-password"
                    viewable
                    required
                />
                <Button type="submit" variant="primary" className="self-start">
                    {t('Change email address')}
                </Button>
            </Form>
        </div>
    );
}

function Emails({ wanted }: { wanted: boolean }) {
    return (
        <section className="flex flex-col gap-6">
            <Heading size="lg" level={2}>
                {t('Emails about your data')}
            </Heading>
            <Switch
                align="start"
                label={t('Send me emails about my data')}
                description={t(
                    'When someone shares a dataset with you directly, when a file in a dataset of yours is ready or could not be used, when someone asks you for access or answers your request, and when someone reports a photo in a collection that you check. Emails that keep your account safe are always sent.',
                )}
                checked={wanted}
                onCheckedChange={(on) => router.put('/account/emails', { wanted: on }, { preserveScroll: true })}
            />
        </section>
    );
}

function TwoStep({ on }: { on: boolean }) {
    return (
        <div className="flex flex-col gap-6">
            <div>
                <Heading size="lg" level={2}>
                    {t('Two-step sign-in')}
                </Heading>
                <Text className="mt-2">
                    {on
                        ? t('It is on. Logging in asks for a code from your authenticator app.')
                        : t('It is off. Turn it on to also ask for a code from an app on your phone when you log in.')}
                </Text>
            </div>
            <Button href="/account/two-step" className="self-start">
                {on ? t('Change two-step sign-in') : t('Set up two-step sign-in')}
            </Button>
        </div>
    );
}

function Password() {
    return (
        <Form
            action="/account/password"
            method="put"
            errorBag="new_password"
            options={{ preserveScroll: true }}
            resetOnSuccess
            resetOnError
            className="flex flex-col gap-6"
        >
            <div>
                <Heading size="lg" level={2}>
                    {t('Password')}
                </Heading>
                <Text className="mt-2">
                    {rich(
                        'A new password signs you out everywhere but here. :tokens keep working until you end them. If you don’t know your password, log out and choose “Forgot password?”.',
                        { tokens: <Link href="/tokens">{t('Access tokens')}</Link> },
                    )}
                </Text>
            </div>
            <Input
                name="current_password"
                type="password"
                label={t('Current password')}
                autoComplete="current-password"
                viewable
                required
            />
            <Input
                name="password"
                type="password"
                label={t('New password')}
                autoComplete="new-password"
                viewable
                required
            />
            <Input
                name="password_confirmation"
                type="password"
                label={t('Confirm new password')}
                autoComplete="new-password"
                viewable
                required
            />
            <Button type="submit" variant="primary" className="self-start">
                {t('Change password')}
            </Button>
        </Form>
    );
}

function Close({
    owned,
    hasPresentations,
    withPassword,
}: {
    owned: Props['owned'];
    hasPresentations: boolean;
    withPassword: boolean;
}) {
    const [isOpen, setIsOpen] = useState(false);
    const isOwner = owned.datasets > 0 || owned.projects > 0;
    const datasets = owned.datasets > 0 && (
        <Link href="/datasets">{tc(owned.datasets, ':count dataset', ':count datasets')}</Link>
    );
    const projects = owned.projects > 0 && (
        <Link href="/projects">{tc(owned.projects, ':count project', ':count projects')}</Link>
    );

    return (
        <section className="flex flex-col gap-6">
            <div>
                <Heading size="lg" level={2}>
                    {t('Close your account')}
                </Heading>
                <Text className="mt-2">
                    {t(
                        'Your name, email address, access tokens and all access that others gave you are deleted. The people whose datasets you opened or downloaded still see that a deleted account did, but not who.',
                    )}
                </Text>
                {hasPresentations && (
                    <Text className="mt-2">
                        {t(
                            'Your drafts of maps, stories and dashboards are deleted with the account. What you published goes to the owner of the project, whose name it then shows.',
                        )}
                    </Text>
                )}
            </div>
            {isOwner ? (
                <Text>
                    {rich('You cannot close it while you own something. Delete your :owned first.', {
                        owned:
                            datasets && projects
                                ? rich(':datasets and :projects', { datasets, projects })
                                : datasets || projects,
                    })}
                    {owned.datasets > 0 && ` ${t('An administrator can also give a dataset to someone else.')}`}
                </Text>
            ) : (
                <Modal
                    open={isOpen}
                    onOpenChange={setIsOpen}
                    trigger={<Button className="self-start">{t('Close account')}</Button>}
                    aria-label={t('Close your account')}
                    className="w-full max-w-lg"
                >
                    <Form
                        action="/account"
                        method="delete"
                        errorBag="close"
                        onSuccess={() => setIsOpen(false)}
                        resetOnError
                        className="flex flex-col gap-6"
                    >
                        <div className="flex flex-col gap-2">
                            <Heading size="lg" level={2}>
                                {t('Close your account?')}
                            </Heading>
                            <Text>{t('This cannot be undone. With a new account, you would start from nothing.')}</Text>
                        </div>
                        {withPassword ? (
                            <Input
                                name="current_password"
                                type="password"
                                label={t('Current password')}
                                description={t('If you don’t know it, log out and choose “Forgot password?”.')}
                                autoComplete="current-password"
                                viewable
                                required
                            />
                        ) : (
                            <Input name="email" type="email" label={t('Your email address, to confirm')} required />
                        )}
                        <Button type="submit" variant="danger" className="self-start">
                            {t('Close account')}
                        </Button>
                    </Form>
                </Modal>
            )}
        </section>
    );
}
