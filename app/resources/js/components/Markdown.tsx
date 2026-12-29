/** The texts of maps and stories: headings, bold, italics, lists and links, and nothing that loads or runs anything. */

import { Link } from '@fluxui-dev/react';
import { Component, type ReactNode } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';

const ALLOWED = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'strong', 'em', 'ul', 'ol', 'li', 'a', 'br'];

/** Only full addresses lead somewhere: not `javascript:`, and not a page of this app. */
const address = (url: string) => (/^(https?:\/\/|mailto:)/i.test(url) ? url : '');

/**
 * Whether marks of quotes, lists or emphasis follow each other so often that drawing them nested would take seconds
 * or fail. A line that only separates holds many of them and nests nothing.
 */
function tooDeep(text: string): boolean {
    const nests = text.replace(/^[ \t]*([-*_])(?:[ \t]*\1){2,}[ \t]*$/gm, '');

    // A line can only go on inside what is nested as far as it is indented, so that is limited too.
    return /(?:(?:[>*_+-]|\d{1,9}[.)])[ \t]*){32}/.test(nests) || /^[ \t]{40}/m.test(nests);
}

/** A text as it was written, for one that cannot be drawn. */
function Plain({ text }: { text: string }) {
    return <p className="whitespace-pre-wrap">{text}</p>;
}

/** No text of an author may take the page with it, and with it the button that takes it down. */
class Guard extends Component<{ text: string; children: ReactNode }, { failed: boolean }> {
    state = { failed: false };

    static getDerivedStateFromError() {
        return { failed: true };
    }

    render() {
        return this.state.failed ? <Plain text={this.props.text} /> : this.props.children;
    }
}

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
            {tooDeep(text) ? (
                <Plain text={text} />
            ) : (
                <Guard key={text} text={text}>
                    <ReactMarkdown
                        skipHtml
                        unwrapDisallowed
                        allowedElements={ALLOWED}
                        urlTransform={address}
                        components={components}
                    >
                        {text}
                    </ReactMarkdown>
                </Guard>
            )}
        </div>
    );
}
