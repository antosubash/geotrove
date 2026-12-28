import { Button, Callout, Checkbox, Input, Link, Separator } from '@fluxui-dev/react';
import { Form, Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import AuthLayout from '@/layouts/AuthLayout';

interface Props {
    institutes: { name: string; url: string }[];
}

export default function Login({ institutes }: Props) {
    const { status, errors, registration_open } = usePage().props;

    return (
        <AuthLayout
            title="Log in to your account"
            description={
                institutes.length > 0
                    ? 'Use your institute account, or your email and password'
                    : 'Enter your email and password below to log in'
            }
            footer={
                registration_open && (
                    <>
                        Don't have an account? <Link href="/register">Sign up</Link>
                    </>
                )
            }
        >
            <Head title="Log in" />

            <Status message={status} className="mb-6" />
            {errors.institute && <Callout variant="danger" heading={errors.institute} className="mb-6" />}

            {institutes.length > 0 && (
                <>
                    <div className="flex flex-col gap-3">
                        {institutes.map(({ name, url }) => (
                            <Button key={url} href={url} className="w-full">
                                Log in with {name}
                            </Button>
                        ))}
                    </div>
                    <Separator text="or" className="my-6" />
                </>
            )}

            <Form action="/login" method="post" resetOnError={['password']} className="flex flex-col gap-6">
                <Input
                    name="email"
                    type="email"
                    label="Email address"
                    placeholder="email@example.com"
                    autoComplete="email"
                    autoFocus
                    required
                />

                <div className="relative">
                    <Input
                        name="password"
                        type="password"
                        label="Password"
                        placeholder="Password"
                        autoComplete="current-password"
                        viewable
                        required
                    />
                    <Link href="/forgot-password" variant="subtle" className="absolute end-0 -top-1.5 py-1.5 text-sm">
                        Forgot password?
                    </Link>
                </div>

                <Checkbox name="remember" label="Remember me" />

                <Button type="submit" variant="primary" className="w-full">
                    Log in
                </Button>
            </Form>
        </AuthLayout>
    );
}
