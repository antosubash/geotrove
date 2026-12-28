import { Button, Input, Text } from '@fluxui-dev/react';
import { useState } from 'react';

interface Props {
    /** What is copied, asked for at the click. */
    value: () => string;
    label: string;
    done: string;
    /** Heads the field to copy from, where the browser refuses. */
    refused: string;
}

export default function CopyButton({ value, label, done, refused }: Props) {
    const [copied, setCopied] = useState<boolean | null>(null);
    const [text, setText] = useState('');

    const copy = async () => {
        const text = value();
        setText(text);
        setCopied(null);
        try {
            // Browsers give no clipboard to a page served without TLS, and may refuse one that has it.
            await navigator.clipboard.writeText(text);
            setCopied(true);
        } catch {
            setCopied(false);
        }
    };

    return (
        <>
            <Button onClick={() => void copy()}>{label}</Button>
            {/* Always there, so that a screen reader hears what is put into it. */}
            <Text aria-live="polite" className="self-center empty:sr-only">
                {copied && done}
            </Text>
            {copied === false && (
                <div className="basis-full">
                    {/* Focus moves to it, so that a screen reader says what happened and the text is selected. */}
                    <Input readOnly autoFocus label={refused} value={text} onFocus={(event) => event.target.select()} />
                </div>
            )}
        </>
    );
}
