import { Menu } from '@base-ui/react/menu';
import { CheckIcon } from '@heroicons/react/16/solid';
import { type ComponentProps, createContext, type ReactElement, type ReactNode, useContext } from 'react';

import { cx } from './cx';

type Align = 'start' | 'center' | 'end';

/** Which side of its button the menu lines up with. */
const Aligned = createContext<Align>('start');

function Dropdown({ align = 'start', children }: { align?: Align; children: ReactNode }) {
    return (
        <Aligned.Provider value={align}>
            {/* A click elsewhere closes it and still reaches what it lands on. The arrows stop at both ends. */}
            <Menu.Root modal={false} loopFocus={false}>
                {children}
            </Menu.Root>
        </Aligned.Provider>
    );
}

/** The button that opens the menu. */
function Trigger({ children }: { children: ReactElement<Record<string, unknown>> }) {
    return <Menu.Trigger render={children} />;
}

function Popup({ className, children }: { className?: string; children: ReactNode }) {
    const align = useContext(Aligned);

    return (
        <Menu.Portal>
            <Menu.Positioner className="z-50" align={align} sideOffset={6} collisionPadding={12}>
                <Menu.Popup
                    className={cx(
                        'max-h-(--available-height) min-w-48 overflow-y-auto rounded-lg border border-zinc-200 bg-white p-1 shadow-lg dark:border-zinc-600 dark:bg-zinc-700',
                        className,
                    )}
                >
                    {children}
                </Menu.Popup>
            </Menu.Positioner>
        </Menu.Portal>
    );
}

function Radio({
    className,
    children,
    ...props
}: Omit<ComponentProps<typeof Menu.RadioItem>, 'className'> & {
    className?: string;
}) {
    return (
        <Menu.RadioItem
            closeOnClick
            className={cx(
                'flex cursor-pointer items-center gap-2 rounded-md py-2 ps-2 pe-3 text-sm font-medium text-zinc-800 data-highlighted:bg-zinc-800/5 dark:text-white dark:data-highlighted:bg-white/10',
                className,
            )}
            {...props}
        >
            <span className="flex size-4 shrink-0 items-center justify-center">
                <Menu.RadioItemIndicator>
                    <CheckIcon aria-hidden="true" className="size-4" />
                </Menu.RadioItemIndicator>
            </span>
            {children}
        </Menu.RadioItem>
    );
}

export default Object.assign(Dropdown, { Trigger, Menu: Popup, RadioGroup: Menu.RadioGroup, Radio });
