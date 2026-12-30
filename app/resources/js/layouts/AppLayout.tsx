import { Avatar, Brand, Button, Callout, Dropdown, Header, Main, Profile, Sidebar, Spacer } from '@fluxui-dev/react';
import {
    ArrowRightEndOnRectangleIcon,
    ArrowRightStartOnRectangleIcon,
    Bars2Icon,
    CheckCircleIcon,
    ClipboardDocumentCheckIcon,
    FlagIcon,
    FolderIcon,
    InboxArrowDownIcon,
    KeyIcon,
    LanguageIcon,
    MagnifyingGlassIcon,
    MapIcon,
    QuestionMarkCircleIcon,
    Square3Stack3DIcon,
    ShieldCheckIcon,
    UserIcon,
    WrenchScrewdriverIcon,
} from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ComponentProps, ReactNode } from 'react';

import Institute from '@/components/Institute';
import { LANGUAGES, chooseLanguage } from '@/components/LanguageSwitch';
import Mark from '@/components/Mark';
import { InPanel, isBesideMap } from '@/lib/beside-map';
import { currentLanguage, t } from '@/lib/i18n';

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
    const {
        name,
        auth,
        attention,
        proposals_waiting: waiting,
        reports_waiting: reports,
        requests_waiting: requests,
        reviews_waiting: reviews,
    } = props;
    // Guests see the catalog and public datasets.
    const user = auth.user;
    const home = user ? '/datasets' : '/catalog';
    // The overview of the administration lists them.
    const warning = !!attention && url.split('?')[0] !== '/admin' && (
        <Callout variant="warning" heading={t('Something needs your attention')} className="mb-6">
            <Callout.Text>
                <Callout.Link href="/admin">{t('See the warnings')}</Callout.Link>
            </Callout.Text>
        </Callout>
    );

    return (
        <div className="min-h-dvh bg-zinc-50 dark:bg-zinc-900">
            <Sidebar
                sticky
                collapsible="mobile"
                role="navigation"
                aria-label={t('Menu')}
                // Always on the dark ground of the brand, so its parts look as they do in the dark theme.
                className="dark bg-ink lg:w-24 lg:gap-2 lg:border-e lg:border-white/10 lg:px-1 lg:[scrollbar-width:thin]"
            >
                <Sidebar.Header className="lg:justify-center">
                    <Sidebar.Brand
                        href={home}
                        name={name}
                        logo={<Mark className="size-6 lg:size-8" />}
                        logoClassName="size-auto rounded-none"
                        className="lg:[&>span:last-child]:sr-only"
                    />
                    <Sidebar.Collapse className="lg:hidden" />
                </Sidebar.Header>
                <Institute className="items-start px-3 lg:items-center lg:px-1 lg:text-center lg:[&>span]:text-xs" />

                {/* In a low window these scroll by themselves, fading out where more follow, so that the account stays in sight. */}
                <Sidebar.Nav
                    aria-label={t('Pages')}
                    className="lg:min-h-32 lg:mask-b-from-[calc(100%-1.25rem)] lg:overflow-y-auto lg:pb-5 lg:[scrollbar-width:thin]"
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
                </Sidebar.Nav>

                <Sidebar.Spacer />

                <Sidebar.Nav aria-label={t('Help and support')}>
                    <Item icon={QuestionMarkCircleIcon} href="/help">
                        {t('Help')}
                    </Item>
                    <Item icon={ShieldCheckIcon} href="/privacy">
                        {t('Privacy')}
                    </Item>
                    <Dropdown position="top" align="start">
                        <Dropdown.Trigger>
                            <Item icon={LanguageIcon} aria-label={`${t('Language')}: ${LANGUAGES[currentLanguage()]}`}>
                                {LANGUAGES[currentLanguage()]}
                            </Item>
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
                    {!user && (
                        <Item icon={ArrowRightEndOnRectangleIcon} href="/login" className={map ? '' : 'max-lg:hidden'}>
                            {t('Log in')}
                        </Item>
                    )}
                </Sidebar.Nav>

                {user && (
                    <Dropdown position="top" align="start" className={map ? 'lg:mx-auto' : 'mx-auto max-lg:hidden'}>
                        <Dropdown.Trigger>
                            <Profile
                                avatar={<Avatar name={user.name} />}
                                chevron={false}
                                aria-label={user.name}
                                className="p-0"
                            />
                        </Dropdown.Trigger>
                        <UserMenu name={user.name} />
                    </Dropdown>
                )}
            </Sidebar>

            {/* Over a map there is no room for it: the menu holds what it has. */}
            {!map && (
                <Header className="bg-white lg:hidden dark:bg-zinc-800">
                    <Sidebar.Toggle
                        className="lg:hidden"
                        icon={Bars2Icon}
                        inset="left"
                        aria-label={t('Open the menu')}
                    />
                    <Brand
                        href={home}
                        name={name}
                        logo={<Mark className="size-6" />}
                        logoClassName="rounded-none"
                        className="min-w-0"
                    />
                    <Spacer />
                    {user ? (
                        <Dropdown position="top" align="end">
                            {/* The initials only: a long name would push the page wider than a phone. */}
                            <Dropdown.Trigger>
                                <Profile avatar={<Avatar size="sm" name={user.name} />} aria-label={user.name} />
                            </Dropdown.Trigger>
                            <UserMenu name={user.name} />
                        </Dropdown>
                    ) : (
                        <Button href="/login" size="sm">
                            {t('Log in')}
                        </Button>
                    )}
                </Header>
            )}

            {map ? (
                <Main
                    role="main"
                    className="relative isolate flex min-w-0 flex-col bg-white p-0! lg:grid lg:grid-cols-[26.25rem_minmax(0,1fr)] lg:grid-rows-[auto_1fr] dark:bg-zinc-800"
                >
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
                </Main>
            ) : (
                <Main
                    inset
                    role="main"
                    className={`lg:m-0 lg:rounded-none lg:border-0 lg:shadow-none ${quiet ? 'bg-zinc-50 dark:bg-zinc-900' : ''}`}
                >
                    {warning}
                    {children}
                </Main>
            )}
        </div>
    );
}

/** Opens the menu where it lies over a map. A wide screen shows the menu anyway. */
export function MenuButton() {
    return (
        <Sidebar.Toggle
            icon={Bars2Icon}
            aria-label={t('Open the menu')}
            className="size-11 bg-white shadow-md lg:hidden print:hidden dark:bg-zinc-800"
        />
    );
}

/**
 * An entry of the menu: a row in the panel of a phone, and a sign above its word in the narrow bar of a wide screen.
 * The current page stands on gold.
 */
function Item({ className = '', ...props }: ComponentProps<typeof Sidebar.Item>) {
    return (
        <Sidebar.Item
            {...props}
            className={`text-white/90! hover:text-white! data-current:bg-gold! data-current:text-night! data-current:[&_[data-flux-navlist-badge]]:bg-night data-current:[&_[data-flux-navlist-badge]]:text-white lg:h-auto lg:min-h-14 lg:shrink-0 lg:flex-col lg:justify-center lg:gap-1 lg:px-0! lg:py-1.5 lg:text-center lg:[&_[data-content]]:w-full lg:[&_[data-content]]:flex-none lg:[&_[data-content]]:text-xs lg:[&_[data-content]]:wrap-break-word lg:[&_[data-content]]:whitespace-normal lg:[&_[data-flux-navlist-badge]]:absolute lg:[&_[data-flux-navlist-badge]]:top-1 lg:[&_[data-flux-navlist-badge]]:right-2 lg:[&_svg]:size-6 ${className}`}
        />
    );
}

function UserMenu({ name }: { name?: string }) {
    return (
        <Dropdown.Menu>
            {name && <Dropdown.Heading className="max-w-60 wrap-anywhere">{name}</Dropdown.Heading>}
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
    );
}
