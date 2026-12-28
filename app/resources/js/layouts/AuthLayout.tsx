import { Card, Heading, Link, Text } from '@fluxui-dev/react';
import type { ReactNode } from 'react';

import LanguageSwitch from '@/components/LanguageSwitch';
import StartLink from '@/components/StartLink';
import { t } from '@/lib/i18n';

interface Props {
    title: string;
    description: string;
    footer?: ReactNode;
    children: ReactNode;
}

export default function AuthLayout({ title, description, footer, children }: Props) {
    return (
        <main className="flex min-h-dvh flex-col items-center justify-center gap-6 bg-zinc-50 p-6 dark:bg-zinc-900">
            <StartLink />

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
                <Text className="mt-6 text-center">
                    <Link href="/privacy" variant="subtle" className="inline-block py-1">
                        {t('Privacy')}
                    </Link>
                </Text>
                <LanguageSwitch className="mx-auto mt-4 max-w-40" />
            </div>
        </main>
    );
}
