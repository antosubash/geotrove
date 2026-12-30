import { Button, Heading } from '@/components/ui';
import { ChevronDownIcon as SmallDownIcon, ChevronUpIcon as SmallUpIcon } from '@heroicons/react/16/solid';
import { ChevronDownIcon, ChevronUpIcon } from '@heroicons/react/24/outline';
import { type ComponentProps, useId, useState } from 'react';

import { useInPanel } from '@/lib/beside-map';

interface Props {
    /** What the button says is behind it. */
    label: string;
    /** Then it is open everywhere, with no button. */
    open?: boolean;
    /** Then it folds only beside or over a map. */
    short?: boolean;
    children: React.ReactNode;
}

/**
 * A long part of a page. On a phone it opens on request; wider screens always show it, unless the page shares them with
 * a map: there every part is a line that opens. It stays in the page when folded, so that a form in it keeps what was
 * typed.
 */
export default function Fold({ label, open = false, short = false, children }: Props) {
    const [asked, setAsked] = useState(false);
    const id = useId();
    const inPanel = useInPanel();
    // What was open stays open when the reason for it ends, or what it says about that would vanish.
    if (open && !asked) setAsked(true);

    if (inPanel) {
        const Chevron = asked ? ChevronUpIcon : ChevronDownIcon;

        return (
            <div>
                {!open && (
                    <h2>
                        <button
                            type="button"
                            className="flex min-h-12 w-full items-center justify-between gap-3 text-start text-sm font-medium text-zinc-800 dark:text-white"
                            aria-expanded={asked}
                            aria-controls={id}
                            onClick={() => setAsked(!asked)}
                        >
                            {label}
                            <Chevron aria-hidden="true" className="size-4 shrink-0 text-zinc-500 dark:text-zinc-300" />
                        </button>
                    </h2>
                )}
                <div id={id} className={`flex flex-col gap-6 pb-6 ${open ? 'pt-6' : asked ? 'pt-1' : 'hidden'}`}>
                    {children}
                </div>
            </div>
        );
    }
    if (short) return children;

    return (
        <div className="flex flex-col gap-4">
            {!open && (
                <Button
                    className="w-full sm:hidden"
                    iconTrailing={asked ? SmallUpIcon : SmallDownIcon}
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

/** The heading of a part that says the same as the line that opened it, and is not said twice. */
export function FoldHeading(props: ComponentProps<typeof Heading>) {
    return useInPanel() ? null : <Heading level={2} {...props} />;
}
