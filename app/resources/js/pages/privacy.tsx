import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import AppLayout from '@/layouts/AppLayout';

/**
 * First what the institute says, then what the software stores. The second part holds only what the code does. Change it
 * together with the code, and promise nothing there on behalf of the institute.
 */
export default function Privacy({ notice }: { notice: string | null }) {
    const { name, institute } = usePage().props;

    return (
        <AppLayout>
            <Head title="Privacy" />

            <div className="flex max-w-2xl flex-col gap-10">
                <Heading size="xl" level={1}>
                    Privacy
                </Heading>

                <section className="flex flex-col gap-3">
                    <Heading size="lg" level={2} className="wrap-anywhere">
                        {institute?.name ?? 'The institute that runs this system'}
                    </Heading>
                    {notice ? (
                        <Text className="whitespace-pre-line wrap-anywhere">{notice}</Text>
                    ) : (
                        <Text>
                            It has not written a notice of its own here yet. Ask it what it does with your data.
                        </Text>
                    )}
                </section>

                <section className="flex flex-col gap-6">
                    <div className="flex flex-col gap-3">
                        <Heading size="lg" level={2}>
                            What {name} stores
                        </Heading>
                        <Text>
                            This part describes the software. It does not say what else the institute does with the
                            data, or which rights you have.
                        </Text>
                    </div>

                    <Part title="Your account">
                        <Fact>
                            Your name, your email address, when you last logged in and your choices on the account page.
                        </Fact>
                        <Fact>
                            Your password only as a hash, from which it cannot be read. What two-step sign-in needs is
                            encrypted.
                        </Fact>
                        <Fact>
                            If you log in with an institute account: the identifier that the institute&apos;s sign-in
                            has for you, and until when you count as staff.
                        </Fact>
                        <Fact>
                            Your access tokens, with their names and when each was last used. The token itself only as a
                            hash.
                        </Fact>
                        <Fact>
                            If someone invites you, your email address and who invited you, also after the invitation
                            has ended.
                        </Fact>
                    </Part>

                    <Part title="Who sees your name">
                        <Fact>
                            Everyone who can open a dataset or project of yours sees your name. If it is public, that is
                            everyone.
                        </Fact>
                        <Fact>
                            When someone shares a dataset or project with you, its owner sees your name and email
                            address. When you share a dataset with someone, the email about it names you and your
                            address.
                        </Fact>
                        <Fact>
                            Administrators see your name, your email address, your groups, when you last logged in and
                            how much you store.
                        </Fact>
                    </Part>

                    <Part title="Access log">
                        <Fact>
                            When you open or download a dataset of someone else, its owner sees your name, what you did,
                            when, and whether it was in a browser, with a script or through an AI assistant.
                        </Fact>
                        <Fact>Visits without an account are listed as a guest, without a network address.</Fact>
                        <Fact>
                            When an administrator adds you to a group that can open a dataset, or removes you from it,
                            the log of that dataset keeps your name and email address as they were then.
                        </Fact>
                        <Fact>The software deletes no lines from this log by itself, however old they are.</Fact>
                    </Part>

                    <Part title="Your visits">
                        <Fact>
                            While you use the pages, also without an account: your network address, the kind of browser
                            and the last page you opened. This is removed some time after your last visit.
                        </Fact>
                        <Fact>
                            Your network address is also remembered for up to a few hours, to limit how much one visitor
                            can ask for and to count a visit to a public dataset once.
                        </Fact>
                        <Fact>
                            Cookies keep you logged in and protect the forms. With “Remember me”, one of them stays for
                            up to 400 days. Your browser also remembers your unfinished uploads.
                        </Fact>
                        <Fact>
                            The pages have no advertising and no tracking, and load nothing from other websites.
                        </Fact>
                    </Part>

                    <Part title="Files you upload">
                        <Fact>
                            A file is kept as it is, with everything in it. Whoever can download it gets all of that,
                            such as names in a table.
                        </Fact>
                        <Fact>
                            Of photos, the place, the time and the direction are read from the file and shown with them.
                        </Fact>
                    </Part>

                    <Part title="What leaves the system">
                        <Fact>Emails to you go through the mail server that the institute has chosen.</Fact>
                        <Fact>
                            What you read with an AI assistant of your own goes to the company that runs the assistant.
                            Owners decide for each dataset whether assistants may read it. Public ones are open to them.
                        </Fact>
                    </Part>

                    <Part title="Changing and removing it">
                        <Fact>
                            On your <Link href="/account">account page</Link> you change your name and email address,
                            and close your account. That removes your name, your email address, your tokens, the
                            invitations to you and all access that you were given.
                        </Fact>
                        <Fact>
                            The lines of the access log stay, without your name. Only the ones about groups keep it, as
                            they were written.
                        </Fact>
                        <Fact>
                            Backups can still hold what was removed. The institute decides how long it keeps them.
                        </Fact>
                    </Part>
                </section>
            </div>
        </AppLayout>
    );
}

function Part({ title, children }: { title: string; children: ReactNode }) {
    return (
        <div>
            <Heading level={3}>{title}</Heading>
            <ul className="mt-2 flex list-disc flex-col gap-1 ps-5 text-zinc-500 dark:text-zinc-400">{children}</ul>
        </div>
    );
}

function Fact({ children }: { children: ReactNode }) {
    return (
        <li>
            <Text>{children}</Text>
        </li>
    );
}
