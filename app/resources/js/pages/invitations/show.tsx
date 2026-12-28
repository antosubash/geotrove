import { Button, Callout, Input, Link, Text } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    token: string;
    email: string;
    inviter: { name: string; email: string } | null;
    step: 'join' | 'log_in' | 'accept' | 'other';
}

/** Names the one who invites, but nothing of the dataset. */
export default function Show({ token, email, inviter, step }: Props) {
    const { name } = usePage().props;
    const title = `Join ${name}`;

    return (
        <AuthLayout
            title={title}
            description={
                inviter
                    ? `${inviter.name} (${inviter.email}) wants to share a dataset with you.`
                    : 'You are invited to create an account.'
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
                        label="Email address"
                        defaultValue={email}
                        autoComplete="username"
                        readOnly
                        variant="filled"
                    />
                    {step === 'join' && <NewAccount />}
                    {step === 'log_in' && <ExistingAccount />}

                    <Button type="submit" variant="primary" className="w-full">
                        {{ join: 'Create account', log_in: 'Log in and accept', accept: 'Accept' }[step]}
                    </Button>
                </Form>
            )}
        </AuthLayout>
    );
}

function NewAccount() {
    return (
        <>
            <Input name="name" label="Name" placeholder="Full name" autoComplete="name" autoFocus required />
            <Input
                name="password"
                type="password"
                label="Password"
                placeholder="Password"
                autoComplete="new-password"
                viewable
                required
            />
            <Input
                name="password_confirmation"
                type="password"
                label="Confirm password"
                placeholder="Confirm password"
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
                label="Password"
                description="You already have an account with this address."
                autoComplete="current-password"
                autoFocus
                viewable
                required
            />
            <Link href="/forgot-password" variant="subtle" className="absolute end-0 -top-1.5 py-1.5 text-sm">
                Forgot password?
            </Link>
            <Text>
                No password? <Link href="/login">Log in another way</Link>, then open the link from your email again.
            </Text>
        </div>
    );
}

function OtherAccount({ email }: { email: string }) {
    const { auth } = usePage().props;

    return (
        <div className="flex flex-col gap-6">
            <Callout variant="warning" heading="You are logged in with another account">
                <Text className="wrap-anywhere">
                    This invitation is for {email}, but you are logged in as {auth.user?.email}. Log out, then open the
                    link from your email again.
                </Text>
            </Callout>
            <Form action="/logout" method="post">
                <Button type="submit" className="w-full">
                    Log out
                </Button>
            </Form>
        </div>
    );
}
