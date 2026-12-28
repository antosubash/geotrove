import { Button, Link } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import AuthLayout from '@/layouts/AuthLayout';
import { t } from '@/lib/i18n';

export default function VerifyEmail({ email }: { email: string }) {
    const { status } = usePage().props;

    return (
        <AuthLayout
            title={t('Confirm your email address')}
            description={t('Open the link we sent to :email. You can use Geotrove after that.', { email })}
            footer={
                <Link href="/logout" method="post">
                    {t('Log out')}
                </Link>
            }
        >
            <Head title={t('Confirm your email address')} />

            <Status message={status} variant="default" className="mb-6" />

            <Form action="/verify-email" method="post">
                <Button type="submit" variant="primary" className="w-full">
                    {t('Send a new link')}
                </Button>
            </Form>
        </AuthLayout>
    );
}
