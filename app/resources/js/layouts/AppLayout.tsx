import { Drawer } from '@base-ui/react/drawer';
import { Bars2Icon, ChevronDownIcon } from '@heroicons/react/20/solid';
import { router, usePage } from '@inertiajs/react';
import { type ReactNode, useEffect, useState } from 'react';

import Mark from '@/components/Mark';
import { AccountMenu, SideBar, SideDrawer } from '@/components/SideMenu';
import { Avatar, Brand, Button, Callout, Dropdown, Link } from '@/components/ui';
import { cx } from '@/components/ui/cx';
import { InPanel, isBesideMap } from '@/lib/beside-map';
import { t } from '@/lib/i18n';

interface Props {
    children: ReactNode;
    /**
     * For a page about a place. The map fills the window: beside a panel with the page on a wide screen, and on a phone
     * behind the page, which scrolls up over it.
     */
    map?: ReactNode;
    /** What stands first in the panel, and on a phone lies over the map. Put a `MenuButton` into it. */
    top?: ReactNode;
    /** On a phone the map then stays in sight, above the page that scrolls beneath it. */
    pinned?: boolean;
    /** A quiet ground, for a page that is made of white tiles. */
    quiet?: boolean;
}

export default function AppLayout({ children, map, top, pinned = false, quiet = false }: Props) {
    const { url, props } = usePage();
    const { name, auth, attention } = props;
    // Guests see the catalog and public datasets.
    const user = auth.user;
    const home = user ? '/datasets' : '/catalog';
    const menu = useMenu();
    // The overview of the administration lists them.
    const warning = !!attention && url.split('?')[0] !== '/admin' && (
        <Callout
            variant="warning"
            heading={t('Something needs your attention')}
            text={
                <Link href="/admin" className="text-inherit dark:text-inherit">
                    {t('See the warnings')}
                </Link>
            }
            className="mb-6"
        />
    );

    return (
        <Drawer.Root swipeDirection="left" open={menu.open} onOpenChange={menu.setOpen}>
            {/* A page of its own scrolls beside the menu on a wide screen. Over a map the window scrolls. */}
            <div className={cx('flex min-h-dvh bg-zinc-50 dark:bg-zinc-900', !map && 'lg:h-dvh print:h-auto')}>
                <SideBar map={!!map} />
                <SideDrawer map={!!map} />
                <div className="flex min-w-0 flex-1 flex-col">
                    {/* Over a map there is no room for it: the menu holds what it has. */}
                    {!map && (
                        <header className="z-10 flex h-14 shrink-0 items-center gap-0 bg-white px-6 lg:hidden dark:bg-zinc-800">
                            <Drawer.Trigger
                                render={
                                    <Button
                                        variant="subtle"
                                        icon={Bars2Icon}
                                        aria-label={t('Open the menu')}
                                        className="-ms-2.5"
                                    />
                                }
                            />
                            <Brand
                                href={home}
                                name={name}
                                logo={<Mark className="size-6" />}
                                className="me-4 min-w-0"
                            />
                            <div className="flex-1" />
                            {user ? (
                                <AccountMenu side="bottom">
                                    {/* The initials only: a long name would push the page wider than a phone. */}
                                    <Dropdown.Trigger>
                                        <button
                                            type="button"
                                            aria-label={user.name}
                                            className="flex shrink-0 cursor-pointer items-center gap-0 rounded-lg p-1 hover:bg-zinc-800/5 dark:hover:bg-white/15"
                                        >
                                            <Avatar size="sm" name={user.name} />
                                            <span className="flex size-8 items-center justify-center">
                                                <ChevronDownIcon aria-hidden="true" className="size-4 text-zinc-400" />
                                            </span>
                                        </button>
                                    </Dropdown.Trigger>
                                </AccountMenu>
                            ) : (
                                <Button href="/login" size="sm">
                                    {t('Log in')}
                                </Button>
                            )}
                        </header>
                    )}

                    {map ? (
                        <main className="relative isolate flex min-w-0 flex-1 flex-col bg-white lg:grid lg:grid-cols-[26.25rem_minmax(0,1fr)] lg:grid-rows-[auto_1fr] dark:bg-zinc-800">
                            <div
                                className={`absolute top-0 z-20 p-3 lg:static lg:p-6 lg:pb-0 ${pinned ? 'pin-map:fixed' : 'inset-x-0'}`}
                            >
                                {top}
                            </div>
                            {/* Tall enough to reach the lower edge of the window, however little it holds. */}
                            <div
                                className={`relative bg-white p-4 pt-5 sm:p-6 lg:pt-4 dark:bg-zinc-800 ${
                                    pinned
                                        ? ''
                                        : 'z-10 -mt-6 min-h-[calc(38svh+1.5rem)] rounded-t-2xl shadow-[0_-4px_16px_rgb(0_0_0/0.12)] lg:mt-0 lg:min-h-0 lg:rounded-none lg:shadow-none'
                                }`}
                            >
                                {warning}
                                <InPanel value={true}>{children}</InPanel>
                            </div>
                            {/* After the page, so that the keyboard gets there last. Its height ignores the bars of a phone's browser, which come and go. */}
                            <div
                                // On a phone the page may cover what the keyboard has just reached.
                                onFocus={(event) => {
                                    if (!pinned && !isBesideMap() && event.target.matches(':focus-visible'))
                                        window.scrollTo({ top: 0 });
                                }}
                                className={`map-ground order-first bg-zinc-100 ${
                                    pinned
                                        ? 'map-pinned relative z-10 h-[42svh] min-h-72 pin-map:sticky pin-map:top-0 lg:sticky lg:top-0'
                                        : 'sticky top-0 h-[62svh] min-h-72'
                                } lg:order-none lg:col-start-2 lg:row-span-2 lg:row-start-1 lg:h-dvh dark:bg-zinc-700`}
                            >
                                {map}
                            </div>
                        </main>
                    ) : (
                        <main
                            // It scrolls on a wide screen, and Inertia has to know: a new page starts at the top, and Back returns.
                            scroll-region=""
                            className={cx(
                                'min-w-0 flex-1 bg-white p-6 lg:min-h-0 lg:overflow-y-auto lg:overscroll-contain lg:p-10 dark:bg-zinc-800',
                                quiet && 'bg-zinc-50 dark:bg-zinc-900',
                            )}
                        >
                            {warning}
                            {children}
                        </main>
                    )}
                </div>
            </div>
        </Drawer.Root>
    );
}

/** Whether the menu of a phone is open. It closes when another page comes, and when the screen gets wide. */
function useMenu() {
    const [open, setOpen] = useState(false);

    useEffect(() => {
        const wide = matchMedia('(min-width: 64rem)');
        const close = () => setOpen(false);
        const stop = router.on('navigate', close);
        wide.addEventListener('change', close);

        return () => {
            stop();
            wide.removeEventListener('change', close);
        };
    }, []);

    return { open, setOpen };
}

/** Opens the menu where it lies over a map. A wide screen shows the menu anyway. */
export function MenuButton() {
    return (
        <Drawer.Trigger
            render={
                <Button
                    variant="subtle"
                    icon={Bars2Icon}
                    aria-label={t('Open the menu')}
                    className="size-11 bg-white shadow-md lg:hidden print:hidden dark:bg-zinc-800"
                />
            }
        />
    );
}
