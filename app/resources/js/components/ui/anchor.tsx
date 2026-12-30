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
export default function Anchor({ href, method, download, target, children, ...props }: AnchorProps) {
    const inApp = href.startsWith('/') && !href.startsWith('//') && download === undefined && !target;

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
