import { Drawer } from '@base-ui/react/drawer';
import {
    ArrowRightEndOnRectangleIcon,
    CheckCircleIcon,
    ClipboardDocumentCheckIcon,
    FlagIcon,
    FolderIcon,
    InboxArrowDownIcon,
    LanguageIcon,
    MagnifyingGlassIcon,
    MapIcon,
    QuestionMarkCircleIcon,
    ShieldCheckIcon,
    Square3Stack3DIcon,
    WrenchScrewdriverIcon,
} from '@heroicons/react/24/outline';
import { ArrowRightStartOnRectangleIcon, KeyIcon, UserIcon, XMarkIcon } from '@heroicons/react/20/solid';
import { usePage } from '@inertiajs/react';
import type { ComponentProps, ComponentType, ReactNode } from 'react';

import Institute from '@/components/Institute';
import { LANGUAGES, chooseLanguage } from '@/components/LanguageSwitch';
import Mark from '@/components/Mark';
import { Avatar, Brand, Button, Dropdown } from '@/components/ui';
import Anchor from '@/components/ui/anchor';
import { cx } from '@/components/ui/cx';
import { currentLanguage, t } from '@/lib/i18n';
import { isCurrent } from '@/lib/menu';

/** Always on the dark ground of the brand, so its parts look as they do in the dark theme. */
const GROUND = 'dark flex flex-col bg-ink text-white [scrollbar-width:thin]';

interface Props {
    /** On a page with a map, a phone has no header, so the menu holds the account and the way in. */
    map: boolean;
}

/** The menu of a wide screen, a narrow bar beside the page. */
export function SideBar({ map }: Props) {
    return (
        <div
            role="navigation"
            aria-label={t('Menu')}
            className={`${GROUND} sticky top-0 z-30 h-dvh w-24 shrink-0 gap-2 overflow-y-auto border-e border-white/10 px-1 py-4 max-lg:hidden print:hidden`}
        >
            <Entries map={map} />
        </div>
    );
}

/** The menu of a phone, which slides in over the page. It stands within a `Drawer.Root`, which a button opens. */
export function SideDrawer({ map }: Props) {
    return (
        <Drawer.Portal>
            <Drawer.Backdrop className="fixed inset-0 z-40 bg-black/10 transition-opacity data-ending-style:opacity-0 data-starting-style:opacity-0 lg:hidden" />
            <Drawer.Viewport className="fixed inset-0 z-40 flex lg:hidden">
                <Drawer.Popup
                    role="navigation"
                    aria-label={t('Menu')}
                    className={`${GROUND} h-full w-64 gap-4 overflow-y-auto overscroll-contain p-4 outline-none transition-transform data-ending-style:-translate-x-full data-starting-style:-translate-x-full data-swiping:transition-none`}
                    style={{ translate: 'var(--drawer-swipe-movement-x, 0px) 0' }}
                >
                    <Entries map={map} drawer />
                </Drawer.Popup>
            </Drawer.Viewport>
        </Drawer.Portal>
    );
}

/** The account button, with its menu. The header of a phone shows it too. */
export function AccountMenu({ side, children }: { side: 'top' | 'bottom'; children: ReactNode }) {
    const { user } = usePage().props.auth;

    return (
        <Dropdown side={side} align={side === 'top' ? 'start' : 'end'}>
            {children}
            <Dropdown.Menu>
                {user?.name && <Dropdown.Heading className="max-w-60 wrap-anywhere">{user.name}</Dropdown.Heading>}
                <Dropdown.Item href="/account" icon={UserIcon}>
                    {t('Account')}
                </Dropdown.Item>
                <Dropdown.Item href="/tokens" icon={KeyIcon}>
                    {t('Access tokens')}
                </Dropdown.Item>
                <Dropdown.Item href="/logout" method="post" icon={ArrowRightStartOnRectangleIcon}>
                    {t('Log out')}
                </Dropdown.Item>
            </Dropdown.Menu>
        </Dropdown>
    );
}

function Entries({ map, drawer = false }: Props & { drawer?: boolean }) {
    const {
        name,
        auth,
        attention,
        proposals_waiting: waiting,
        reports_waiting: reports,
        requests_waiting: requests,
        reviews_waiting: reviews,
    } = usePage().props;
    const user = auth.user;

    return (
        <>
            <div className="flex min-h-10 shrink-0 items-center justify-between gap-2 lg:justify-center">
                <Brand
                    href={user ? '/datasets' : '/catalog'}
                    name={name}
                    logo={<Mark className="size-6 lg:size-8" />}
                    className="min-w-0 rounded-lg px-2 lg:[&>span]:sr-only"
                />
                {drawer && (
                    <Drawer.Close
                        render={<Button variant="subtle" icon={XMarkIcon} aria-label={t('Close the menu')} />}
                    />
                )}
            </div>
            <Institute className="items-start px-3 lg:items-center lg:px-1 lg:text-center lg:[&>span]:text-xs" />

            {/* In a low window these scroll by themselves, fading out where more follow, so that the account stays in sight. */}
            <nav
                aria-label={t('Pages')}
                className="flex flex-col lg:min-h-32 lg:overflow-y-auto lg:mask-b-from-[calc(100%-1.25rem)] lg:pb-5 lg:[scrollbar-width:thin]"
            >
                {user && (
                    <Item icon={MapIcon} href="/datasets">
                        {t('Datasets')}
                    </Item>
                )}
                {user && (
                    <Item icon={FolderIcon} href="/projects">
                        {t('Projects')}
                    </Item>
                )}
                {user && (
                    <Item icon={Square3Stack3DIcon} href="/presentations">
                        {t('Maps')}
                    </Item>
                )}
                <Item icon={MagnifyingGlassIcon} href="/catalog">
                    {t('Catalog')}
                </Item>
                {waiting > 0 && (
                    <Item icon={CheckCircleIcon} href="/proposals" badge={waiting}>
                        {t('To confirm')}
                    </Item>
                )}
                {requests > 0 && (
                    <Item icon={InboxArrowDownIcon} href="/access-requests?view=waiting" badge={requests}>
                        {t('Requests')}
                    </Item>
                )}
                {reviews > 0 && (
                    <Item icon={ClipboardDocumentCheckIcon} href="/reviews" badge={reviews}>
                        {t('To review')}
                    </Item>
                )}
                {reports > 0 && (
                    <Item icon={FlagIcon} href="/reports" badge={reports}>
                        {t('Reports')}
                    </Item>
                )}
                {user?.is_admin && (
                    <Item icon={WrenchScrewdriverIcon} href="/admin" badge={attention || undefined}>
                        {t('Administration')}
                    </Item>
                )}
            </nav>

            <nav aria-label={t('Help and support')} className="mt-auto flex shrink-0 flex-col">
                <Item icon={QuestionMarkCircleIcon} href="/help">
                    {t('Help')}
                </Item>
                <Item icon={ShieldCheckIcon} href="/privacy">
                    {t('Privacy')}
                </Item>
                <Dropdown side="top">
                    <Dropdown.Trigger>
                        <button
                            type="button"
                            aria-label={`${t('Language')}: ${LANGUAGES[currentLanguage()]}`}
                            className={`${ENTRY} data-popup-open:bg-white/7`}
                        >
                            <Inside icon={LanguageIcon}>{LANGUAGES[currentLanguage()]}</Inside>
                        </button>
                    </Dropdown.Trigger>
                    <Dropdown.Menu>
                        <Dropdown.RadioGroup value={currentLanguage()} onValueChange={chooseLanguage}>
                            {Object.entries(LANGUAGES).map(([code, language]) => (
                                <Dropdown.Radio key={code} value={code} lang={code}>
                                    {language}
                                </Dropdown.Radio>
                            ))}
                        </Dropdown.RadioGroup>
                    </Dropdown.Menu>
                </Dropdown>
                {!user && (!drawer || map) && (
                    <Item icon={ArrowRightEndOnRectangleIcon} href="/login">
                        {t('Log in')}
                    </Item>
                )}
            </nav>

            {user && (!drawer || map) && (
                <div className="shrink-0 lg:mx-auto">
                    <AccountMenu side="top">
                        <Dropdown.Trigger>
                            <button type="button" aria-label={user.name} className="flex cursor-pointer rounded-md">
                                <Avatar name={user.name} />
                            </button>
                        </Dropdown.Trigger>
                    </AccountMenu>
                </div>
            )}
        </>
    );
}

/** A row in the menu of a phone, and a sign above its word in the narrow bar of a wide screen. */
const ENTRY =
    'relative my-px flex h-10 w-full shrink-0 cursor-pointer items-center gap-3 rounded-lg border border-transparent px-3 text-sm font-medium text-white/90 hover:bg-white/7 hover:text-white lg:h-auto lg:min-h-14 lg:flex-col lg:justify-center lg:gap-1 lg:px-0 lg:py-1.5 lg:text-center';

/** The current page stands on gold. */
const CURRENT = 'bg-gold text-night hover:bg-gold hover:text-night';

function Inside({
    icon: Icon,
    badge,
    current = false,
    children,
}: {
    icon: ComponentType<ComponentProps<'svg'>>;
    badge?: number;
    current?: boolean;
    children: ReactNode;
}) {
    return (
        <>
            <Icon aria-hidden="true" className="size-4 shrink-0 lg:size-6" />
            <span className="flex-1 truncate text-start lg:w-full lg:flex-none lg:text-center lg:text-xs lg:wrap-break-word lg:whitespace-normal">
                {children}
            </span>
            {badge !== undefined && (
                <span
                    className={`min-w-5 rounded-sm px-1 py-0.5 text-center text-xs lg:absolute lg:top-1 lg:right-2 ${
                        current ? 'bg-night text-white' : 'bg-zinc-400/40 text-white'
                    }`}
                >
                    {badge}
                </span>
            )}
        </>
    );
}

function Item({
    href,
    icon,
    badge,
    children,
}: {
    href: string;
    icon: ComponentType<ComponentProps<'svg'>>;
    badge?: number;
    children: ReactNode;
}) {
    const current = isCurrent(usePage().url, href);

    return (
        <Anchor href={href} aria-current={current ? 'page' : undefined} className={cx(ENTRY, current && CURRENT)}>
            <Inside icon={icon} badge={badge} current={current}>
                {children}
            </Inside>
        </Anchor>
    );
}
