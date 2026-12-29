/** The texts of maps and stories: headings, bold, italics, lists and links, and nothing that loads or runs anything. */

import { Link } from '@fluxui-dev/react';
import { Component, type ReactNode } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';

const ALLOWED = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'strong', 'em', 'ul', 'ol', 'li', 'a', 'br'];

/** Only full addresses lead somewhere: not `javascript:`, and not a page of this app. */
const address = (url: string) => (/^(https?:\/\/|mailto:)/i.test(url) ? url : '');

/** The marks of quotes and lists that a line starts with, which alone can nest something in something. */
const OPENING = /^(?:[ \t]*(?:>|(?:[-+*]|\d{1,9}[.)])(?![^ \t])))*/;

/**
 * Whether drawing a text could nest so deeply that it takes seconds or fails. What is nested is opened at the start of
 * a line, and stays open on the next one only as far as that is indented or marked again, so both are limited. Lines
 * end where Markdown ends them, which is not at every place where a pattern with `m` would.
 */
function tooDeep(text: string): boolean {
    return (
        /[*_]{32}/.test(text) ||
        text
            .replace(/^\uFEFF/, '')
            .split(/\r\n?|\n/)
            .some((line) => /^[ \t]{40}/.test(line) || (OPENING.exec(line)![0].match(/[>*+\-.)]/g)?.length ?? 0) > 64)
    );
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
