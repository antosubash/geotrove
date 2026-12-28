import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';

export default function ConfirmPassword() {
    return (
        <AuthLayout
            title="Confirm your password"
            description="Enter your password again before you continue"
            footer={
                <>
                    Don’t know it? Log out and choose “Forgot password?”, or go back to{' '}
                    <Link href="/account">your account</Link>
                </>
            }
        >
            <Head title="Confirm your password" />

            <Form action="/confirm-password" method="post" resetOnError className="flex flex-col gap-6">
                <Input
                    name="password"
                    type="password"
                    label="Password"
                    autoComplete="current-password"
                    viewable
                    autoFocus
                    required
                />

                <Button type="submit" variant="primary" className="w-full">
                    Continue
                </Button>
            </Form>
        </AuthLayout>
    );
}
