import { Brand } from '@fluxui-dev/react';
import { usePage } from '@inertiajs/react';

import Mark from '@/components/Mark';

/** The logo and name above a page without navigation. They lead to the start page. */
export default function StartLink() {
    // An error page may lack any of the shared props.
    const { name } = usePage().props as { name?: string };

    return (
        <Brand
            href="/"
            name={name ?? 'Geotrove'}
            logo={<Mark className="size-8" />}
            logoClassName="size-8 rounded-none"
            className="me-0 [--text-sm:1.5rem]"
        />
    );
}
