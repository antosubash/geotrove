import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';
import { rich, t } from '@/lib/i18n';

interface Props {
    /** They can open no other page before they have set up two-step sign-in. */
    sets_up_two_step: boolean;
}

export default function ConfirmPassword({ sets_up_two_step }: Props) {
    const logOut = (
        <Link href="/logout" method="post">
            {t('Log out')}
        </Link>
    );

    return (
        <AuthLayout
            title={t('Confirm your password')}
            description={
                sets_up_two_step
                    ? t('You need two-step sign-in here. Enter your password again to set it up.')
                    : t('Enter your password again before you continue')
            }
            footer={
                sets_up_two_step
                    ? rich('Don’t know it? :logOut and choose “Forgot password?”', { logOut })
                    : rich('Don’t know it? :logOut and choose “Forgot password?”, or :account', {
                          logOut,
                          account: <Link href="/account">{t('go back to your account')}</Link>,
                      })
            }
        >
            <Head title={t('Confirm your password')} />

            <Form action="/confirm-password" method="post" resetOnError className="flex flex-col gap-6">
                <Input
                    name="password"
                    type="password"
                    label={t('Password')}
                    autoComplete="current-password"
                    viewable
                    autoFocus
                    required
                />

                <Button type="submit" variant="primary" className="w-full">
                    {t('Continue')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
