import { Button } from '@fluxui-dev/react';
import { ChevronDownIcon, ChevronUpIcon } from '@fluxui-dev/react/icons';
import { useId, useState } from 'react';

interface Props {
    /** What the button on a phone says is behind it. */
    label: string;
    /** Then it is open on a phone too, with no button. */
    open?: boolean;
    children: React.ReactNode;
}

/**
 * A long part of a page. On a phone it opens on request; wider screens always show it. It stays in the page when
 * folded, so that a form in it keeps what was typed.
 */
export default function Fold({ label, open = false, children }: Props) {
    const [asked, setAsked] = useState(false);
    const id = useId();
    // What was open stays open when the reason for it ends, or what it says about that would vanish.
    if (open && !asked) setAsked(true);

    return (
        <div className="flex flex-col gap-4">
            {!open && (
                <Button
                    className="w-full sm:hidden"
                    iconTrailing={asked ? ChevronUpIcon : ChevronDownIcon}
                    aria-expanded={asked}
                    aria-controls={id}
                    onClick={() => setAsked(!asked)}
                >
                    {label}
                </Button>
            )}
            <div id={id} className={`flex flex-col gap-6 ${open || asked ? '' : 'max-sm:hidden'}`}>
                {children}
            </div>
        </div>
    );
}
