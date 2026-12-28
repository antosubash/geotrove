import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';
import { rich, t } from '@/lib/i18n';

export default function TwoStepChallenge() {
    return (
        <AuthLayout
            title={t('Enter your code')}
            description={t('Open your authenticator app and enter the 6 digits it shows')}
            footer={<>{rich('Or, return to :login', { login: <Link href="/login">{t('log in')}</Link> })}</>}
        >
            <Head title={t('Enter your code')} />

            <Form action="/login/code" method="post" resetOnError className="flex flex-col gap-6">
                {/* Not a number field: recovery codes have letters, and a code may start with 0. */}
                <Input
                    name="code"
                    label={t('Code')}
                    description={t(
                        'Without your phone, enter one of your recovery codes instead. If you have neither, ask an administrator for help.',
                    )}
                    autoComplete="one-time-code"
                    autoCapitalize="none"
                    spellCheck={false}
                    autoFocus
                    required
                />

                <Button type="submit" variant="primary" className="w-full">
                    {t('Log in')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
