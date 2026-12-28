import { Button, Callout, Checkbox, Input, Link, Separator } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import AuthLayout from '@/layouts/AuthLayout';
import { rich, t } from '@/lib/i18n';

interface Props {
    institutes: { name: string; url: string }[];
}

export default function Login({ institutes }: Props) {
    const { status, errors, registration_open } = usePage().props;

    return (
        <AuthLayout
            title={t('Log in to your account')}
            description={
                institutes.length > 0
                    ? t('Use your institute account, or your email and password')
                    : t('Enter your email and password below to log in')
            }
            footer={
                registration_open && (
                    <>
                        {rich("Don't have an account? :signup", {
                            signup: <Link href="/register">{t('Sign up')}</Link>,
                        })}
                    </>
                )
            }
        >
            <Head title={t('Log in')} />

            <Status message={status} className="mb-6" />
            {errors.institute && <Callout variant="danger" heading={errors.institute} className="mb-6" />}

            {institutes.length > 0 && (
                <>
                    <div className="flex flex-col gap-3">
                        {institutes.map(({ name, url }) => (
                            <Button key={url} href={url} className="w-full">
                                {t('Log in with :name', { name })}
                            </Button>
                        ))}
                    </div>
                    <Separator text={t('or')} className="my-6" />
                </>
            )}

            <Form action="/login" method="post" resetOnError={['password']} className="flex flex-col gap-6">
                <Input
                    name="email"
                    type="email"
                    label={t('Email address')}
                    placeholder="email@example.com"
                    autoComplete="email"
                    autoFocus
                    required
                />

                <div className="relative">
                    <Input
                        name="password"
                        type="password"
                        label={t('Password')}
                        placeholder={t('Password')}
                        autoComplete="current-password"
                        viewable
                        required
                    />
                    <Link href="/forgot-password" variant="subtle" className="absolute end-0 -top-1.5 py-1.5 text-sm">
                        {t('Forgot password?')}
                    </Link>
                </div>

                <Checkbox name="remember" label={t('Remember me')} />

                <Button type="submit" variant="primary" className="w-full">
                    {t('Log in')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
