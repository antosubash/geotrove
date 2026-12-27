import { Button, Callout, Dropdown, Header, Main, Profile, Sidebar, Spacer } from '@fluxui-dev/react';
import {
    ArrowRightStartOnRectangleIcon,
    Bars2Icon,
    KeyIcon,
    MagnifyingGlassIcon,
    MapIcon,
    WrenchScrewdriverIcon,
} from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

export default function AppLayout({ children }: { children: ReactNode }) {
    const { url, props } = usePage();
    const { name, auth, attention } = props;
    // Guests see the catalog, and later public datasets.
    const user = auth.user;

    return (
        <div className="min-h-dvh bg-zinc-50 dark:bg-zinc-900">
            <Sidebar sticky collapsible className="bg-zinc-50 dark:bg-zinc-900">
                <Sidebar.Header>
                    <Sidebar.Brand
                        href={user ? '/datasets' : '/catalog'}
                        name={name}
                        logo={<span className="font-semibold">{name.charAt(0)}</span>}
                        logoClassName="bg-accent text-accent-foreground"
                    />
                    <Sidebar.Collapse className="in-data-flux-sidebar-on-desktop:not-in-data-flux-sidebar-collapsed-desktop:-mr-2" />
                </Sidebar.Header>

                <Sidebar.Nav>
                    {user && (
                        <Sidebar.Item icon={MapIcon} href="/datasets">
                            Datasets
                        </Sidebar.Item>
                    )}
                    <Sidebar.Item icon={MagnifyingGlassIcon} href="/catalog">
                        Catalog
                    </Sidebar.Item>
                    {user?.is_admin && (
                        <Sidebar.Item icon={WrenchScrewdriverIcon} href="/admin" badge={attention || undefined}>
                            Administration
                        </Sidebar.Item>
                    )}
                </Sidebar.Nav>

                <Sidebar.Spacer />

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
                <Spacer />
                {user ? (
                    <Dropdown position="top" align="end">
                        <Dropdown.Trigger>
                            <Profile name={user.name} />
                        </Dropdown.Trigger>
                        <UserMenu />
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

function UserMenu() {
    return (
        <Dropdown.Menu>
            <Dropdown.Item href="/tokens" icon={KeyIcon}>
                Access tokens
            </Dropdown.Item>
            <Dropdown.Item href="/logout" method="post" icon={ArrowRightStartOnRectangleIcon}>
                Log out
            </Dropdown.Item>
        </Dropdown.Menu>
    );
}
