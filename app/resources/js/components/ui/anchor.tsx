import { Link as InertiaLink } from '@inertiajs/react';
import type { ComponentProps } from 'react';

export type AnchorProps = ComponentProps<'a'> & {
    href: string;
    /** Anything but GET is a button that sends, not a place to go to. */
    method?: 'post' | 'put' | 'patch' | 'delete';
};

/**
 * A link to a page of this app goes through Inertia, which draws the next page without a reload. Everything else, such
 * as another website or a file to save, is a plain link.
 */
/** Whether an address is a page of this app, which is served from `origin`. */
export function isInApp(href: string, origin: string | undefined): boolean {
    if (href.startsWith('?') || (href.startsWith('/') && !href.startsWith('//'))) {
        return true;
    }

    // Laravel's pages of a list come with the whole address.
    return origin !== undefined && href.startsWith(`${origin}/`);
}

export default function Anchor({ href, method, download, target, children, ...props }: AnchorProps) {
    const inApp = isInApp(href, globalThis.location?.origin) && download === undefined && !target;

    if (!inApp) {
        return (
            <a href={href} download={download} target={target} {...props}>
                {children}
            </a>
        );
    }

    return (
        <InertiaLink
            {...(props as ComponentProps<typeof InertiaLink>)}
            href={href}
            method={method}
            as={method ? 'button' : 'a'}
        >
            {children}
        </InertiaLink>
    );
}
