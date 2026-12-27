import { Heading, Text } from '@fluxui-dev/react';
import type { ReactNode } from 'react';

/** A name with its address. `children` goes beside the name, such as a badge. */
export default function Person({ name, email, children }: { name: string; email: string; children?: ReactNode }) {
    return (
        <div className="min-w-0 whitespace-normal">
            <div className="flex flex-wrap items-center gap-2">
                <Heading className="wrap-anywhere">{name}</Heading>
                {children}
            </div>
            <Text size="sm" className="wrap-anywhere">
                {email}
            </Text>
        </div>
    );
}
