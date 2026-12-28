import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';
import { rich, t } from '@/lib/i18n';

export default function Register() {
    return (
        <AuthLayout
            title={t('Create an account')}
            description={t('Enter your details below to create your account')}
            footer={<>{rich('Already have an account? :login', { login: <Link href="/login">{t('Log in')}</Link> })}</>}
        >
            <Head title={t('Register')} />

            <Form
                action="/register"
                method="post"
                resetOnError={['password', 'password_confirmation']}
                className="flex flex-col gap-6"
            >
                <Input
                    name="name"
                    label={t('Name')}
                    placeholder={t('Full name')}
                    autoComplete="name"
                    autoFocus
                    required
                />

                <Input
                    name="email"
                    type="email"
                    label={t('Email address')}
                    placeholder="email@example.com"
                    autoComplete="email"
                    required
                />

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

                <Button type="submit" variant="primary" className="w-full">
                    {t('Create account')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
