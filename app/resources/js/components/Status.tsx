import { Callout } from '@fluxui-dev/react';
import { useEffect, useState } from 'react';

interface Props {
    message?: string | null | false;
    text?: string;
    variant?: 'success' | 'default';
    className?: string;
}

/**
 * Says that something was done. A screen reader only reads out what appears in a place that it already knows. So the
 * place is there first and the words follow, also on a page that has just been opened with them.
 */
export default function Status({ message, text, variant = 'success', className = '' }: Props) {
    const [isReady, setIsReady] = useState(false);
    useEffect(() => {
        const timer = setTimeout(() => setIsReady(true), 100);

        return () => clearTimeout(timer);
    }, []);

    return (
        <div role="status" className="empty:sr-only">
            {isReady && message && <Callout variant={variant} heading={message} text={text} className={className} />}
        </div>
    );
}
