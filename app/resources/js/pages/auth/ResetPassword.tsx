import { Button, Input } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';
import { t } from '@/lib/i18n';

interface Props {
    token: string;
    email: string;
}

export default function ResetPassword({ token, email }: Props) {
    return (
        <AuthLayout title={t('Reset password')} description={t('Please enter your new password below')}>
            <Head title={t('Reset password')} />

            <Form
                action="/reset-password"
                method="post"
                transform={(data) => ({ ...data, token, email })}
                resetOnError={['password', 'password_confirmation']}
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

                <Input
                    name="password"
                    type="password"
                    label={t('Password')}
                    placeholder={t('Password')}
                    autoComplete="new-password"
                    autoFocus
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

                <Button type="submit" variant="primary" className="w-full">
                    {t('Reset password')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
