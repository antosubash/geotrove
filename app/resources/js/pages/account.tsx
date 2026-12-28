import { Button, Callout, Heading, Input, Link, Modal, Separator, Switch, Text } from '@fluxui-dev/react';
import { Form, Head, router, usePage } from '@inertiajs/react';
import { useState } from 'react';

import Status from '@/components/Status';
import AppLayout from '@/layouts/AppLayout';
import { t } from '@/lib/i18n';

interface Props {
    /** The address that waits to be confirmed. */
    new_email: string | null;
    wants_emails: boolean;
    two_step: boolean;
    only_through_institute: boolean;
    owned: { datasets: number; projects: number };
}

export default function Account({ new_email, wants_emails, two_step, only_through_institute, owned }: Props) {
    const { status, errors, auth } = usePage().props;
    const user = auth.user;
    if (!user) {
        return null;
    }

    return (
        <AppLayout>
            <Head title="Account" />

            <div className="flex max-w-xl flex-col gap-8">
                <Heading size="xl" level={1}>
                    Account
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
                <Link href="/reports/mine" className="self-start">
                    {t('Photos you have reported')}
                </Link>
                <Separator />
                <Close owned={owned} withPassword={!only_through_institute} />
            </div>
        </AppLayout>
    );
}

function FromInstitute({ name, email }: { name: string; email: string }) {
    return (
        <div className="flex flex-col gap-6">
            <Text>
                You sign in with your institute account. Your name and email address came from there when you first
                signed in, and cannot be changed here. You have no password here, and any second step when you sign in
                is the institute’s own.
            </Text>
            <Input label="Name" value={name} readOnly />
            <Input label="Email address" value={email} readOnly />
        </div>
    );
}

function Name({ name }: { name: string }) {
    return (
        <Form action="/account" method="patch" options={{ preserveScroll: true }} className="flex flex-col gap-6">
            <Input name="name" label="Name" autoComplete="name" defaultValue={name} maxLength={255} required />
            <Button type="submit" variant="primary" className="self-start">
                Save name
            </Button>
        </Form>
    );
}

function Email({ email, newEmail }: { email: string; newEmail: string | null }) {
    return (
        <div className="flex flex-col gap-6">
            <div>
                <Heading size="lg" level={2}>
                    Email address
                </Heading>
                <Text className="mt-2 wrap-anywhere">
                    Your address is {email}. A new one counts only after you open the link that we send to it. We also
                    tell your old address.
                </Text>
            </div>

            {newEmail && (
                <Form action="/account/email" method="delete" options={{ preserveScroll: true }}>
                    <Callout
                        heading={<span className="wrap-anywhere">{newEmail} is not confirmed yet</span>}
                        text="Open the link in the email within 60 minutes. For another link, enter the address again below."
                        actions={
                            <Button type="submit" size="sm">
                                Keep my old address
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
                <Input name="email" type="email" label="New email address" autoComplete="email" required />
                <Input
                    name="current_password"
                    type="password"
                    label="Current password"
                    autoComplete="current-password"
                    viewable
                    required
                />
                <Button type="submit" variant="primary" className="self-start">
                    Change email address
                </Button>
            </Form>
        </div>
    );
}

function Emails({ wanted }: { wanted: boolean }) {
    return (
        <section className="flex flex-col gap-6">
            <Heading size="lg" level={2}>
                Emails about your data
            </Heading>
            <Switch
                align="start"
                label="Send me emails about my data"
                description="When someone shares a dataset with you directly, and when a file in a dataset of yours is ready or could not be used. Emails that keep your account safe are always sent."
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
                    Two-step sign-in
                </Heading>
                <Text className="mt-2">
                    {on
                        ? 'It is on. Logging in asks for a code from your authenticator app.'
                        : 'It is off. Turn it on to also ask for a code from an app on your phone when you log in.'}
                </Text>
            </div>
            <Button href="/account/two-step" className="self-start">
                {on ? 'Change two-step sign-in' : 'Set up two-step sign-in'}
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
                    Password
                </Heading>
                <Text className="mt-2">
                    A new password signs you out everywhere but here. <Link href="/tokens">Access tokens</Link> keep
                    working until you end them. If you don’t know your password, log out and choose “Forgot password?”.
                </Text>
            </div>
            <Input
                name="current_password"
                type="password"
                label="Current password"
                autoComplete="current-password"
                viewable
                required
            />
            <Input name="password" type="password" label="New password" autoComplete="new-password" viewable required />
            <Input
                name="password_confirmation"
                type="password"
                label="Confirm new password"
                autoComplete="new-password"
                viewable
                required
            />
            <Button type="submit" variant="primary" className="self-start">
                Change password
            </Button>
        </Form>
    );
}

function Close({ owned, withPassword }: { owned: Props['owned']; withPassword: boolean }) {
    const [isOpen, setIsOpen] = useState(false);
    const isOwner = owned.datasets > 0 || owned.projects > 0;

    return (
        <section className="flex flex-col gap-6">
            <div>
                <Heading size="lg" level={2}>
                    Close your account
                </Heading>
                <Text className="mt-2">
                    Your name, email address, access tokens and all access that others gave you are deleted. The people
                    whose datasets you opened or downloaded still see that a deleted account did, but not who.
                </Text>
            </div>
            {isOwner ? (
                <Text>
                    You cannot close it while you own something. Delete your{' '}
                    {owned.datasets > 0 && <Link href="/datasets">{counted(owned.datasets, 'dataset')}</Link>}
                    {owned.datasets > 0 && owned.projects > 0 && ' and '}
                    {owned.projects > 0 && <Link href="/projects">{counted(owned.projects, 'project')}</Link>} first.
                    {owned.datasets > 0 && ' An administrator can also give a dataset to someone else.'}
                </Text>
            ) : (
                <Modal
                    open={isOpen}
                    onOpenChange={setIsOpen}
                    trigger={<Button className="self-start">Close account</Button>}
                    aria-label="Close your account"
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
                                Close your account?
                            </Heading>
                            <Text>This cannot be undone. With a new account, you would start from nothing.</Text>
                        </div>
                        {withPassword ? (
                            <Input
                                name="current_password"
                                type="password"
                                label="Current password"
                                description="If you don’t know it, log out and choose “Forgot password?”."
                                autoComplete="current-password"
                                viewable
                                required
                            />
                        ) : (
                            <Input name="email" type="email" label="Your email address, to confirm" required />
                        )}
                        <Button type="submit" variant="danger" className="self-start">
                            Close account
                        </Button>
                    </Form>
                </Modal>
            )}
        </section>
    );
}

function counted(number: number, what: string) {
    return `${number} ${what}${number === 1 ? '' : 's'}`;
}
