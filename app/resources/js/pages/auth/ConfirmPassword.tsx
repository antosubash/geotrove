import { Button, Input, Link } from '@fluxui-dev/react';
import { Form, Head } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    /** They can open no other page before they have set up two-step sign-in. */
    sets_up_two_step: boolean;
}

export default function ConfirmPassword({ sets_up_two_step }: Props) {
    const logOut = (
        <Link href="/logout" method="post">
            Log out
        </Link>
    );

    return (
        <AuthLayout
            title="Confirm your password"
            description={
                sets_up_two_step
                    ? 'You need two-step sign-in here. Enter your password again to set it up.'
                    : 'Enter your password again before you continue'
            }
            footer={
                <>
                    Don’t know it? {logOut} and choose “Forgot password?”
                    {!sets_up_two_step && (
                        <>
                            , or go back to <Link href="/account">your account</Link>
                        </>
                    )}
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
