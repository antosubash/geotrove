import { Avatar, Brand, Button, Callout, Dropdown, Header, Main, Profile, Sidebar, Spacer } from '@fluxui-dev/react';
import {
    ArrowRightStartOnRectangleIcon,
    Bars2Icon,
    CheckCircleIcon,
    ClipboardDocumentCheckIcon,
    FlagIcon,
    FolderIcon,
    InboxArrowDownIcon,
    KeyIcon,
    MagnifyingGlassIcon,
    MapIcon,
    QuestionMarkCircleIcon,
    Square3Stack3DIcon,
    ShieldCheckIcon,
    UserIcon,
    WrenchScrewdriverIcon,
} from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import Institute from '@/components/Institute';
import LanguageSwitch from '@/components/LanguageSwitch';
import Mark from '@/components/Mark';
import { t } from '@/lib/i18n';

export default function AppLayout({ children }: { children: ReactNode }) {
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

    return (
        <div className="min-h-dvh bg-zinc-50 dark:bg-zinc-900">
            <Sidebar
                sticky
                collapsible
                role="navigation"
                aria-label={t('Menu')}
                className="bg-zinc-50 dark:bg-zinc-900"
            >
                <Sidebar.Header>
                    <Sidebar.Brand
                        href={home}
                        name={name}
                        logo={<Mark className="size-6" />}
                        logoClassName="rounded-none"
                    />
                    <Sidebar.Collapse className="in-data-flux-sidebar-on-desktop:not-in-data-flux-sidebar-collapsed-desktop:-mr-2" />
                </Sidebar.Header>
                <Institute className="items-start px-3 in-data-flux-sidebar-collapsed-desktop:hidden" />

                <Sidebar.Nav aria-label={t('Pages')}>
                    {user && (
                        <Sidebar.Item icon={MapIcon} href="/datasets">
                            {t('Datasets')}
                        </Sidebar.Item>
                    )}
                    {user && (
                        <Sidebar.Item icon={FolderIcon} href="/projects">
                            {t('Projects')}
                        </Sidebar.Item>
                    )}
                    {user && (
                        <Sidebar.Item icon={Square3Stack3DIcon} href="/presentations">
                            {t('Maps')}
                        </Sidebar.Item>
                    )}
                    <Sidebar.Item icon={MagnifyingGlassIcon} href="/catalog">
                        {t('Catalog')}
                    </Sidebar.Item>
                    {waiting > 0 && (
                        <Sidebar.Item icon={CheckCircleIcon} href="/proposals" badge={waiting}>
                            {t('To confirm')}
                        </Sidebar.Item>
                    )}
                    {requests > 0 && (
                        <Sidebar.Item icon={InboxArrowDownIcon} href="/access-requests?view=waiting" badge={requests}>
                            {t('Requests for access')}
                        </Sidebar.Item>
                    )}
                    {reviews > 0 && (
                        <Sidebar.Item icon={ClipboardDocumentCheckIcon} href="/reviews" badge={reviews}>
                            {t('Reviews')}
                        </Sidebar.Item>
                    )}
                    {reports > 0 && (
                        <Sidebar.Item icon={FlagIcon} href="/reports" badge={reports}>
                            {t('Reports')}
                        </Sidebar.Item>
                    )}
                    {user?.is_admin && (
                        <Sidebar.Item icon={WrenchScrewdriverIcon} href="/admin" badge={attention || undefined}>
                            {t('Administration')}
                        </Sidebar.Item>
                    )}
                </Sidebar.Nav>

                <Sidebar.Spacer />

                <Sidebar.Nav aria-label={t('Help and support')}>
                    <Sidebar.Item icon={QuestionMarkCircleIcon} href="/help">
                        {t('Help')}
                    </Sidebar.Item>
                    <Sidebar.Item icon={ShieldCheckIcon} href="/privacy">
                        {t('Privacy')}
                    </Sidebar.Item>
                </Sidebar.Nav>

                <LanguageSwitch className="in-data-flux-sidebar-collapsed-desktop:hidden" />

                {user ? (
                    <Dropdown position="top" align="start" className="max-lg:hidden">
                        <Dropdown.Trigger>
                            <Sidebar.Profile name={user.name} />
                        </Dropdown.Trigger>
                        <UserMenu />
                    </Dropdown>
                ) : (
                    <Button href="/login" className="max-lg:hidden">
                        {t('Log in')}
                    </Button>
                )}
            </Sidebar>

            <Header className="bg-white lg:hidden dark:bg-zinc-800">
                <Sidebar.Toggle className="lg:hidden" icon={Bars2Icon} inset="left" />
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

            <Main inset role="main" className="lg:ms-0">
                {/* The overview of the administration lists them. */}
                {!!attention && url.split('?')[0] !== '/admin' && (
                    <Callout variant="warning" heading={t('Something needs your attention')} className="mb-6">
                        <Callout.Text>
                            <Callout.Link href="/admin">{t('See the warnings')}</Callout.Link>
                        </Callout.Text>
                    </Callout>
                )}
                {children}
            </Main>
        </div>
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
