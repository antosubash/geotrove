import { Avatar, Brand, Button, Callout, Dropdown, Header, Main, Profile, Sidebar, Spacer } from '@fluxui-dev/react';
import {
    ArrowRightStartOnRectangleIcon,
    Bars2Icon,
    CheckCircleIcon,
    FolderIcon,
    KeyIcon,
    MagnifyingGlassIcon,
    MapIcon,
    QuestionMarkCircleIcon,
    ShieldCheckIcon,
    UserIcon,
    WrenchScrewdriverIcon,
} from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import Institute from '@/components/Institute';
import Mark from '@/components/Mark';

/** A page of the project, not of this app: a plain link, which Inertia does not follow. */
const GUIDE = 'https://github.com/antosubash/geotrove/blob/main/docs/guide.md';

export default function AppLayout({ children }: { children: ReactNode }) {
    const { url, props } = usePage();
    const { name, auth, attention, proposals_waiting: waiting } = props;
    // Guests see the catalog and public datasets.
    const user = auth.user;
    const home = user ? '/datasets' : '/catalog';

    return (
        <div className="min-h-dvh bg-zinc-50 dark:bg-zinc-900">
            <Sidebar sticky collapsible className="bg-zinc-50 dark:bg-zinc-900">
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

                <Sidebar.Nav>
                    {user && (
                        <Sidebar.Item icon={MapIcon} href="/datasets">
                            Datasets
                        </Sidebar.Item>
                    )}
                    {user && (
                        <Sidebar.Item icon={FolderIcon} href="/projects">
                            Projects
                        </Sidebar.Item>
                    )}
                    <Sidebar.Item icon={MagnifyingGlassIcon} href="/catalog">
                        Catalog
                    </Sidebar.Item>
                    {waiting > 0 && (
                        <Sidebar.Item icon={CheckCircleIcon} href="/proposals" badge={waiting}>
                            To confirm
                        </Sidebar.Item>
                    )}
                    {user?.is_admin && (
                        <Sidebar.Item icon={WrenchScrewdriverIcon} href="/admin" badge={attention || undefined}>
                            Administration
                        </Sidebar.Item>
                    )}
                </Sidebar.Nav>

                <Sidebar.Spacer />

                <Sidebar.Nav>
                    <Sidebar.Item icon={QuestionMarkCircleIcon} href={GUIDE} render={<a href={GUIDE} />}>
                        User guide
                    </Sidebar.Item>
                    <Sidebar.Item icon={ShieldCheckIcon} href="/privacy">
                        Privacy
                    </Sidebar.Item>
                </Sidebar.Nav>

                {user ? (
                    <Dropdown position="top" align="start" className="max-lg:hidden">
                        <Dropdown.Trigger>
                            <Sidebar.Profile name={user.name} />
                        </Dropdown.Trigger>
                        <UserMenu />
                    </Dropdown>
                ) : (
                    <Button href="/login" className="max-lg:hidden">
                        Log in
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
                        Log in
                    </Button>
                )}
            </Header>

            <Main inset className="lg:ms-0">
                {/* The overview of the administration lists them. */}
                {!!attention && url.split('?')[0] !== '/admin' && (
                    <Callout variant="warning" heading="Something needs your attention" className="mb-6">
                        <Callout.Text>
                            <Callout.Link href="/admin">See the warnings</Callout.Link>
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
                Account
            </Dropdown.Item>
            <Dropdown.Item href="/tokens" icon={KeyIcon}>
                Access tokens
            </Dropdown.Item>
            <Dropdown.Item href="/logout" method="post" icon={ArrowRightStartOnRectangleIcon}>
                Log out
            </Dropdown.Item>
        </Dropdown.Menu>
    );
}
