import { Button, Callout, Input, Link, Text } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';
import { msg, rich, t } from '@/lib/i18n';

interface Props {
    token: string;
    email: string;
    inviter: { name: string; email: string } | null;
    step: 'join' | 'log_in' | 'accept' | 'other';
}

/** Names the one who invites, but nothing of the dataset. */
export default function Show({ token, email, inviter, step }: Props) {
    const { name } = usePage().props;
    const title = t('Join :name', { name });

    return (
        <AuthLayout
            title={title}
            description={
                inviter
                    ? t(':name (:email) wants to share a dataset with you.', inviter)
                    : t('You are invited to create an account.')
            }
        >
            <Head title={title} />

            {step === 'other' ? (
                <OtherAccount email={email} />
            ) : (
                <Form
                    action="/invitations"
                    method="post"
                    transform={(data) => ({ ...data, token })}
                    resetOnError={['password', 'password_confirmation']}
                    disableWhileProcessing
                    className="flex flex-col gap-6"
                >
                    <Input
                        name="email"
                        type="email"
                        label={t('Email address')}
                        defaultValue={email}
                        autoComplete="username"
                        readOnly
                        variant="filled"
                    />
                    {step === 'join' && <NewAccount />}
                    {step === 'log_in' && <ExistingAccount />}

                    <Button type="submit" variant="primary" className="w-full">
                        {t(
                            { join: msg('Create account'), log_in: msg('Log in and accept'), accept: msg('Accept') }[
                                step
                            ],
                        )}
                    </Button>
                </Form>
            )}
        </AuthLayout>
    );
}

function NewAccount() {
    return (
        <>
            <Input name="name" label={t('Name')} placeholder={t('Full name')} autoComplete="name" autoFocus required />
            <Input
                name="password"
                type="password"
                label={t('Password')}
                placeholder={t('Password')}
                autoComplete="new-password"
                viewable
                required
            />
            <Input
                name="password_confirmation"
                type="password"
                label={t('Confirm password')}
                placeholder={t('Confirm password')}
                autoComplete="new-password"
                viewable
                required
            />
        </>
    );
}

function ExistingAccount() {
    return (
        <div className="relative flex flex-col gap-2">
            <Input
                name="password"
                type="password"
                label={t('Password')}
                description={t('You already have an account with this address.')}
                autoComplete="current-password"
                autoFocus
                viewable
                required
            />
            <Link href="/forgot-password" variant="subtle" className="absolute end-0 -top-1.5 py-1.5 text-sm">
                {t('Forgot password?')}
            </Link>
            <Text>
                {rich('No password? :login, then open the link from your email again.', {
                    login: <Link href="/login">{t('Log in another way')}</Link>,
                })}
            </Text>
        </div>
    );
}

function OtherAccount({ email }: { email: string }) {
    const { auth } = usePage().props;

    return (
        <div className="flex flex-col gap-6">
            <Callout variant="warning" heading={t('You are logged in with another account')}>
                <Text className="wrap-anywhere">
                    {t(
                        'This invitation is for :email, but you are logged in as :other. Log out, then open the link from your email again.',
                        { email, other: auth.user?.email ?? '' },
                    )}
                </Text>
            </Callout>
            <Form action="/logout" method="post">
                <Button type="submit" className="w-full">
                    {t('Log out')}
                </Button>
            </Form>
        </div>
    );
}
