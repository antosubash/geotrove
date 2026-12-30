import { router, usePage } from '@inertiajs/react';

import Pagination from '@/components/Pagination';

/** What `paginate` of the server sends. */
export interface Paginator {
    current_page?: number;
    last_page?: number;
}

interface Props {
    of: Paginator;
    /** The parameter of the address that holds the page, if not `page`. */
    name?: string;
}

/** Moves through a list that the server cut into pages, and keeps what the address already asks for. */
export default function PagesOfList({ of, name = 'page' }: Props) {
    const { url } = usePage();
    const { current_page: current = 1, last_page: last = 1 } = of;

    if (last <= 1) return null;

    function open(page: number) {
        const address = new URL(url, window.location.origin);
        address.searchParams.set(name, String(page));
        router.get(address.pathname + address.search);
    }

    return <Pagination className="mt-4" current={current} last={last} onPageChange={open} />;
}
