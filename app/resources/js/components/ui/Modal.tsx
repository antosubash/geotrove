import { Dialog } from '@base-ui/react/dialog';
import { XMarkIcon } from '@heroicons/react/20/solid';
import { type ComponentProps, type ReactElement, type ReactNode, useRef } from 'react';

import { t } from '@/lib/i18n';

import { cx } from './cx';

type Props = {
    open?: boolean;
    onOpenChange?: (open: boolean) => void;
    /** The button that opens it. */
    trigger?: ReactElement<Record<string, unknown>>;
    'aria-label'?: string;
    /** Where the focus goes once it has closed, if not back to what opened it. */
    finalFocus?: ComponentProps<typeof Dialog.Popup>['finalFocus'];
    className?: string;
    children: ReactNode;
};

function Modal({ open, onOpenChange, trigger, className, children, ...props }: Props) {
    const popup = useRef<HTMLDivElement>(null);

    return (
        <Dialog.Root open={open} onOpenChange={(opened) => onOpenChange?.(opened)}>
            {trigger && <Dialog.Trigger render={trigger} />}
            <Dialog.Portal>
                <Dialog.Backdrop className="fixed inset-0 z-50 bg-black/10 transition-opacity data-ending-style:opacity-0 data-starting-style:opacity-0 dark:bg-black/40" />
                <Dialog.Popup
                    ref={popup}
                    // On the dialog itself, so that what it says is read before the first field.
                    initialFocus={popup}
                    className={cx(
                        'fixed top-1/2 left-1/2 z-50 max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-lg -translate-1/2 overflow-y-auto rounded-xl bg-white p-6 shadow-lg ring-1 ring-black/5 transition data-ending-style:opacity-0 data-starting-style:opacity-0 dark:bg-zinc-800 dark:ring-white/10',
                        className,
                    )}
                    {...props}
                >
                    {children}
                    <Dialog.Close
                        aria-label={t('Close')}
                        className="absolute top-4 right-4 flex size-8 cursor-pointer items-center justify-center rounded-md text-zinc-400 hover:bg-zinc-800/5 hover:text-zinc-800 dark:hover:bg-white/15 dark:hover:text-white"
                    >
                        <XMarkIcon aria-hidden="true" className="size-5" />
                    </Dialog.Close>
                </Dialog.Popup>
            </Dialog.Portal>
        </Dialog.Root>
    );
}

/** Makes the button inside it close the dialog. */
function Close({ children }: { children: ReactElement<Record<string, unknown>> }) {
    return <Dialog.Close render={children} />;
}

export default Object.assign(Modal, { Close });
