/** The texts of maps and stories: headings, bold, italics, lists and links, and nothing that loads or runs anything. */

import { Link } from '@fluxui-dev/react';
import ReactMarkdown, { type Components } from 'react-markdown';

const ALLOWED = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'strong', 'em', 'ul', 'ol', 'li', 'a', 'br'];

/** A link elsewhere, such as `javascript:` or a page of this app, leads nowhere. */
const address = (url: string) => (/^(https?:|mailto:)/i.test(url) ? url : '');

/** The page has a heading of its own, so those of a text start one level further down. */
const components: Components = {
    h1: ({ children }) => <h2 className="text-xl font-semibold">{children}</h2>,
    h2: ({ children }) => <h3 className="text-lg font-semibold">{children}</h3>,
    h3: ({ children }) => <h4 className="font-semibold">{children}</h4>,
    h4: ({ children }) => <h4 className="font-semibold">{children}</h4>,
    h5: ({ children }) => <h4 className="font-semibold">{children}</h4>,
    h6: ({ children }) => <h4 className="font-semibold">{children}</h4>,
    ul: ({ children }) => <ul className="list-disc ps-6">{children}</ul>,
    ol: ({ children, start }) => (
        <ol start={start} className="list-decimal ps-6">
            {children}
        </ol>
    ),
    a: ({ href, children }) =>
        href ? (
            <Link href={href} rel="noreferrer nofollow">
                {children}
            </Link>
        ) : (
            <>{children}</>
        ),
};

export default function Markdown({ text }: { text: string }) {
    return (
        <div className="flex flex-col gap-3 text-sm text-zinc-600 wrap-anywhere dark:text-zinc-300">
            <ReactMarkdown
                skipHtml
                unwrapDisallowed
                allowedElements={ALLOWED}
                urlTransform={address}
                components={components}
            >
                {text}
            </ReactMarkdown>
        </div>
    );
}
