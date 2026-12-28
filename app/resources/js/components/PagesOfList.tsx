import type { PaginationProps } from '@fluxui-dev/react';
import { router, usePage } from '@inertiajs/react';

import Pagination from '@/components/Pagination';

interface Props {
    of: PaginationProps['paginator'];
}

/** Moves through a list that the server cut into pages, and keeps what the address already asks for. */
export default function PagesOfList({ of }: Props) {
    const { url } = usePage();
    // What `paginate` of the server sends. Flux's type also allows the form of an API resource.
    const { current_page: current = 1, last_page: last = 1 } = of as { current_page?: number; last_page?: number };

    if (last <= 1) return null;

    function open(page: number) {
        const address = new URL(url, window.location.origin);
        address.searchParams.set('page', String(page));
        router.get(address.pathname + address.search);
    }

    return <Pagination className="mt-4" current={current} last={last} onPageChange={open} />;
}
