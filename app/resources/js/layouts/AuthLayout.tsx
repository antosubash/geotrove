import { Brand, Card, Heading, Text } from '@fluxui-dev/react';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import Mark from '@/components/Mark';

interface Props {
    title: string;
    description: string;
    footer?: ReactNode;
    children: ReactNode;
}

export default function AuthLayout({ title, description, footer, children }: Props) {
    const { name } = usePage().props;

    return (
        <div className="flex min-h-dvh flex-col items-center justify-center gap-6 bg-zinc-50 p-6 dark:bg-zinc-900">
            <Brand
                href="/"
                name={name}
                logo={<Mark className="size-8" />}
                logoClassName="size-8 rounded-none"
                className="me-0 [--text-sm:1.5rem]"
            />

            <div className="w-full max-w-sm">
                <Card size="lg">
                    <div className="mb-6 text-center">
                        <Heading size="xl" level={1}>
                            {title}
                        </Heading>
                        <Text className="mt-2 break-words">{description}</Text>
                    </div>

                    {children}
                </Card>

                {footer && <Text className="mt-6 text-center">{footer}</Text>}
            </div>
        </div>
    );
}
