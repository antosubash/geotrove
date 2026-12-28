import { Callout } from '@fluxui-dev/react';

/**
 * Says that something was done. The place for it is there before the words are, because a screen reader only reads out
 * what appears in a place that it already knows.
 */
export default function Status({ message, className = '' }: { message?: string | null | false; className?: string }) {
    return (
        <div role="status" className="empty:sr-only">
            {message && <Callout variant="success" heading={message} className={className} />}
        </div>
    );
}
