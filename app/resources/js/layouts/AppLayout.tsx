import { Brand, Dropdown, Header, Main, Profile, Sidebar, Spacer } from '@fluxui-dev/react';
import {
    ArrowRightStartOnRectangleIcon,
    Bars2Icon,
    KeyIcon,
    MapIcon,
    WrenchScrewdriverIcon,
} from '@fluxui-dev/react/icons';
import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import Mark from '@/components/Mark';

export default function AppLayout({ children }: { children: ReactNode }) {
    const { name, auth } = usePage().props;
    const user = auth.user!;

    return (
        <div className="min-h-dvh bg-zinc-50 dark:bg-zinc-900">
            <Sidebar sticky collapsible className="bg-zinc-50 dark:bg-zinc-900">
                <Sidebar.Header>
                    <Sidebar.Brand
                        href="/datasets"
                        name={name}
                        logo={<Mark className="size-6" />}
                        logoClassName="rounded-none"
                    />
                    <Sidebar.Collapse className="in-data-flux-sidebar-on-desktop:not-in-data-flux-sidebar-collapsed-desktop:-mr-2" />
                </Sidebar.Header>

                <Sidebar.Nav>
                    <Sidebar.Item icon={MapIcon} href="/datasets">
                        Datasets
                    </Sidebar.Item>
                    {user.is_admin && (
                        <Sidebar.Item icon={WrenchScrewdriverIcon} href="/admin">
                            Administration
                        </Sidebar.Item>
                    )}
                </Sidebar.Nav>

                <Sidebar.Spacer />

                <Dropdown position="top" align="start" className="max-lg:hidden">
                    <Dropdown.Trigger>
                        <Sidebar.Profile name={user.name} />
                    </Dropdown.Trigger>
                    <UserMenu />
                </Dropdown>
            </Sidebar>

            <Header className="bg-white lg:hidden dark:bg-zinc-800">
                <Sidebar.Toggle className="lg:hidden" icon={Bars2Icon} inset="left" />
                <Brand
                    href="/datasets"
                    name={name}
                    logo={<Mark className="size-6" />}
                    logoClassName="rounded-none"
                    className="min-w-0"
                />
                <Spacer />
                <Dropdown position="top" align="end">
                    <Dropdown.Trigger>
                        <Profile name={user.name} />
                    </Dropdown.Trigger>
                    <UserMenu />
                </Dropdown>
            </Header>

            <Main inset className="lg:ms-0">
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
