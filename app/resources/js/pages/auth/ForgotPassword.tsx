import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import AuthLayout from '@/layouts/AuthLayout';
import { rich, t } from '@/lib/i18n';

export default function ForgotPassword() {
    const { status } = usePage().props;

    return (
        <AuthLayout
            title={t('Forgot password')}
            description={t('Enter your email to receive a password reset link')}
            footer={<>{rich('Or, return to :login', { login: <Link href="/login">{t('log in')}</Link> })}</>}
        >
            <Head title={t('Forgot password')} />

            <Status message={status} className="mb-6" />

            <Form action="/forgot-password" method="post" className="flex flex-col gap-6">
                <Input
                    name="email"
                    type="email"
                    label={t('Email address')}
                    placeholder="email@example.com"
                    autoComplete="email"
                    autoFocus
                    required
                />

                <Button type="submit" variant="primary" className="w-full">
                    {t('Email password reset link')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
