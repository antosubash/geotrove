import { Menu } from '@base-ui/react/menu';
import { CheckIcon } from '@heroicons/react/16/solid';
import {
    type ComponentProps,
    type ComponentType,
    createContext,
    type ReactElement,
    type ReactNode,
    useContext,
} from 'react';

import Anchor from './anchor';
import { cx } from './cx';

type Align = 'start' | 'center' | 'end';

type Side = 'top' | 'bottom';

/** Which side of its button the menu opens on, and which edge it lines up with. */
const Placed = createContext<{ side: Side; align: Align }>({ side: 'bottom', align: 'start' });

function Dropdown({ side = 'bottom', align = 'start', children }: { side?: Side; align?: Align; children: ReactNode }) {
    return (
        <Placed.Provider value={{ side, align }}>
            {/* A click elsewhere closes it and still reaches what it lands on. The arrows stop at both ends. */}
            <Menu.Root modal={false} loopFocus={false}>
                {children}
            </Menu.Root>
        </Placed.Provider>
    );
}

/** The button that opens the menu. */
function Trigger({ children }: { children: ReactElement<Record<string, unknown>> }) {
    return <Menu.Trigger render={children} />;
}

function Popup({ className, children }: { className?: string; children: ReactNode }) {
    const { side, align } = useContext(Placed);

    return (
        <Menu.Portal>
            <Menu.Positioner className="z-50" side={side} align={align} sideOffset={6} collisionPadding={12}>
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

const ITEM =
    'flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-start text-sm font-medium text-zinc-800 data-highlighted:bg-zinc-800/5 dark:text-white dark:data-highlighted:bg-white/10';

/** A place to go to, or with a `method` something to send. */
function Item({
    href,
    method,
    icon: Icon,
    children,
}: {
    href: string;
    method?: 'post';
    icon: ComponentType<{ className?: string }>;
    children: ReactNode;
}) {
    const inside = (
        <>
            <Icon aria-hidden="true" className="size-5 shrink-0 text-zinc-400" />
            {children}
        </>
    );

    return method ? (
        <Menu.Item className={ITEM} nativeButton render={<Anchor href={href} method={method} />}>
            {inside}
        </Menu.Item>
    ) : (
        <Menu.LinkItem className={ITEM} closeOnClick render={<Anchor href={href} />}>
            {inside}
        </Menu.LinkItem>
    );
}

/** Says whose or what the entries below are. */
function Heading({ className, children }: { className?: string; children: ReactNode }) {
    return (
        <Menu.Group>
            <Menu.GroupLabel
                className={cx('px-2 pt-2 pb-1 text-xs font-medium text-zinc-500 dark:text-zinc-300', className)}
            >
                {children}
            </Menu.GroupLabel>
        </Menu.Group>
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

export default Object.assign(Dropdown, { Trigger, Menu: Popup, Item, Heading, RadioGroup: Menu.RadioGroup, Radio });
