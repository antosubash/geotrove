import { Brand } from '@fluxui-dev/react';
import { usePage } from '@inertiajs/react';

import Institute from '@/components/Institute';
import Mark from '@/components/Mark';

/** The logo and name above a page without navigation, which lead to the start page. The institute stands below. */
export default function StartLink() {
    // An error page may lack any of the shared props.
    const { name } = usePage().props as { name?: string };

    return (
        <div className="flex max-w-full flex-col items-center gap-4">
            <Brand
                href="/"
                name={name ?? 'Geotrove'}
                logo={<Mark className="size-8" />}
                logoClassName="size-8 rounded-none"
                className="me-0 [--text-sm:1.5rem]"
            />
            <Institute className="max-w-xs items-center text-center" />
        </div>
    );
}
