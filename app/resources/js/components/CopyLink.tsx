import { Button, Input, Text } from '@fluxui-dev/react';
import { useState } from 'react';

/** Copies the address of a page of this platform. Having the address gives nobody access to what it shows. */
export default function CopyLink({ path }: { path: string }) {
    const [copied, setCopied] = useState<boolean | null>(null);
    const [address, setAddress] = useState('');

    const copy = async () => {
        const address = new URL(path, window.location.origin).href;
        setAddress(address);
        setCopied(null);
        try {
            // Browsers give no clipboard to a page served without TLS, and may refuse one that has it.
            await navigator.clipboard.writeText(address);
            setCopied(true);
        } catch {
            setCopied(false);
        }
    };

    return (
        <>
            <Button onClick={() => void copy()}>Copy link</Button>
            {/* Always there, so that a screen reader hears what is put into it. */}
            <Text aria-live="polite" className="self-center empty:sr-only">
                {copied && 'Link copied'}
            </Text>
            {copied === false && (
                <div className="basis-full">
                    {/* Focus moves to it, so that a screen reader says what happened and the address is selected. */}
                    <Input
                        readOnly
                        autoFocus
                        label="Your browser did not copy it. Copy the link from here."
                        value={address}
                        onFocus={(event) => event.target.select()}
                    />
                </div>
            )}
        </>
    );
}
