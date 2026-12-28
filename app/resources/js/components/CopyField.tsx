import { Button, Input, Text } from '@fluxui-dev/react';
import { useId, useRef, useState } from 'react';

import { copyText } from '@/lib/copy';

/**
 * A value to take somewhere else, such as a token, with a button that copies it. It says "Copied" only when it was:
 * the button that Flux puts into a field says so also when the browser gave it no clipboard.
 */
export default function CopyField({ label, value }: { label: string; value: string }) {
    const [copied, setCopied] = useState<boolean | null>(null);
    const field = useRef<HTMLInputElement>(null);
    const said = useId();

    const copy = async () => {
        setCopied(null);
        const didCopy = await copyText(value);
        setCopied(didCopy);
        // Selected, so that it can be copied by hand.
        if (!didCopy) field.current?.focus();
    };

    return (
        <div className="flex flex-col gap-3">
            <Input
                ref={field}
                label={label}
                value={value}
                readOnly
                aria-describedby={said}
                className="font-mono"
                onFocus={(event) => event.target.select()}
            />
            <div className="flex flex-wrap items-center gap-3">
                <Button onClick={() => void copy()}>Copy</Button>
                {/* Always there, so that a screen reader hears what is put into it. */}
                <Text id={said} aria-live="polite">
                    {copied === true && 'Copied'}
                    {copied === false && 'Your browser did not copy it. Copy it from the field by hand.'}
                </Text>
            </div>
        </div>
    );
}
