import { Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

import AppLayout from '@/layouts/AppLayout';
import { rich, t } from '@/lib/i18n';

/**
 * First what the institute says, then what the software stores. The second part holds only what the code does. Change it
 * together with the code, and promise nothing there on behalf of the institute.
 */
interface Props {
    notice: string | null;
    /** Who drafts texts, while the institute has set a provider. No company if it is a server of the institute. */
    ai: { company: string | null } | null;
}

export default function Privacy({ notice, ai }: Props) {
    const { name, institute } = usePage().props;

    return (
        <AppLayout>
            <Head title={t('Privacy')} />

            <div className="flex max-w-2xl flex-col gap-10">
                <Heading size="xl" level={1}>
                    {t('Privacy')}
                </Heading>

                <section className="flex flex-col gap-3">
                    <Heading size="lg" level={2} className="wrap-anywhere">
                        {institute?.name ?? t('The institute that runs this system')}
                    </Heading>
                    {notice ? (
                        <Text className="whitespace-pre-line wrap-anywhere">{notice}</Text>
                    ) : (
                        <Text>
                            {t('It has not written a notice of its own here yet. Ask it what it does with your data.')}
                        </Text>
                    )}
                </section>

                <section className="flex flex-col gap-6">
                    <div className="flex flex-col gap-3">
                        <Heading size="lg" level={2}>
                            {t('What :name stores', { name })}
                        </Heading>
                        <Text>
                            {t(
                                'This part describes the software. It does not say what else the institute does with the data, which logs its servers keep, or which rights you have.',
                            )}
                        </Text>
                    </div>

                    <Part title={t('Your account')}>
                        <Fact>
                            {t(
                                'Your name, your email address and when you confirmed it, when you last logged in, and your choices on the account page.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your password only as a hash, from which it cannot be read. What two-step sign-in needs is encrypted.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                "Until when you count as staff. If you log in with an institute account, also the identifier that the institute's sign-in has for you.",
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Which datasets, projects and groups you have access to, until when, and which administrator added you to a group.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Whether you are an administrator, whether your account is disabled, and a storage limit of your own.',
                            )}
                        </Fact>
                        <Fact>{t('Which datasets you marked as favourites. Other people do not see that.')}</Fact>
                        <Fact>
                            {t(
                                'The language you chose, if you chose one: on your account, and in a cookie of this browser.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your access tokens, with their names and when each was last used. The token itself only as a hash.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'If someone invites you, your email address and who invited you. An invitation that was used or has run out is removed some time later, after 30 days unless the institute chose another time.',
                            )}
                        </Fact>
                    </Part>
                    <Part title={t('What you write and upload')}>
                        <Fact>
                            {t(
                                'What you write about datasets and projects, such as titles, authors and keywords. Everyone who can open them reads it.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your maps, stories and dashboards. While they are drafts, only you see them, AI assistants if you let them, and those who review them if you send them for a review. Once you publish one in a project, everyone who can open the project reads it and sees your name. Datasets in it that a reader may not open are left out.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your files, with everything in them. Whoever can download a file gets all of that, such as names in a table.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Each photo as the camera made it, also with faces and number plates, and a copy in which those that were found are covered. The place, the time and the direction come from the photo. Its owner can change the place. Unless they choose to keep the originals, each one is deleted 30 days after its photo was checked.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Who else can open a collection of photos sees only the covered copies that someone has checked, with the place, the time and the direction, and never an original.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'A corrected file does not replace the one before. Deleting the dataset deletes all its files.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When you ask for access to a dataset: what you write, the time, the terms that you accepted, and the answer of its owner. That stays until the dataset is deleted or you close your account. A request that ended without an answer is removed after the same time as an old invitation.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When someone has to review a dataset, a map, a story or a dashboard of yours before everyone gets it: what you write to the reviewers, the time, who decided and what they answered. That stays until it is deleted, without the names of those who have closed their accounts.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'What you report about a photo, with the time and that it was you. The owner and the editors of the collection and the administrators read the report, but do not see who sent it. You see what became of it. It stays until the collection is deleted, without your name once you close your account. Who decided about it is stored too. The owner sees that in the access log if the photo was withheld or deleted, and nobody sees it otherwise.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'If you check a collection of photos, which reports you were told about by email, and when, until the report goes or you close your account.',
                            )}
                        </Fact>
                        <Fact>
                            {t('What an AI assistant wants to change or share in your name, for about 30 days.')}
                        </Fact>
                    </Part>
                    <Part title={t('Who sees your name')}>
                        <Fact>
                            {t(
                                'Everyone who can open a dataset or project of yours sees your name. If it is public, or you let everyone find it, that is everyone, and public photos are listed for other maps and websites with your name if you name no authors.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When someone shares a dataset or project with you, its owner sees your name and email address. When you share a dataset with someone, the email about it names you and your address.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When you write to the owner of a dataset, they get your name and email address with the message. You do not see their address unless they answer.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When you ask for access to a dataset, its owner sees your name, your email address, whether you are staff, and what you wrote. If the dataset gets a new owner, they see the requests that were answered.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'If your institute has someone review what goes to everyone, the group that does this sees the dataset, or the draft of your map, story or dashboard, with your name and what you wrote, from the time you send it until one of them has decided. Administrators do not review.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Administrators see your name, your email address, your groups, when you last logged in, how much you store and which of your files could not be converted, without the names of files or datasets. An administrator can open a private dataset for one hour if they give a reason, but not a collection of photos. The owner gets their name, email address and reason by email. Of the photos in collections, they see single ones that were reported, until someone has decided about the report.',
                            )}
                        </Fact>
                        <Fact>{t('Whoever runs the server can reach everything that is stored on it.')}</Fact>
                    </Part>
                    <Part title={t('Access log')}>
                        <Fact>
                            {t(
                                'When you open or download a dataset of someone else, its owner sees your name, what you did, when, and whether it was in a browser, with a script or through an AI assistant.',
                            )}
                        </Fact>
                        <Fact>{t('Visits without an account are listed as a guest, without a network address.')}</Fact>
                        <Fact>
                            {t('A map of a public dataset that another website shows counts as such a visit too.')}
                        </Fact>
                        <Fact>
                            {t(
                                'When an administrator changes a group that can open a dataset, the log of that dataset keeps the names and email addresses of the administrator and of whoever was added or removed, as they were then. If you get in through such a group, your lines name the administrator who added you.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When an administrator opens a private dataset, its log keeps their name, email address and reason, and what they open and download.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When an administrator gives a dataset to a new owner, its log keeps the names and email addresses of all three. Both owners get an email that names the administrator.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When someone withholds a photo of a collection, shows it again or deletes it, the log keeps their name and email address and the name of the file. Who checked a photo is stored too, but shown to nobody.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When an administrator looks at a reported photo that they could not see otherwise, the log keeps their name and email address and the name of the file.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'If a search engine asks, the line says so, without its name. The software counts from this log how often each dataset was opened and downloaded on each day, without any names. The owner sees those numbers, everyone who can open a public dataset sees its totals, and administrators see only the totals of all datasets.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'When an editor asks for a draft of the details by AI, the owner sees their name, the time, and whether anything left the institute.',
                            )}
                        </Fact>
                        <Fact>{t('The software deletes no lines from this log by itself, however old they are.')}</Fact>
                    </Part>
                    <Part title={t('Your visits')}>
                        <Fact>
                            {t(
                                'While you use the pages, also without an account: your network address, the kind of browser and the last page you opened. This is removed some time after your last visit.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your network address, and the email address that you type to log in, are also remembered for up to a day. This limits how much one visitor can ask for, and counts a visit to a public dataset once.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Cookies keep you logged in and protect the forms. With “Remember me”, one of them stays for up to 400 days. Your browser also remembers your unfinished uploads.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'The pages have no advertising and no tracking. They load nothing from other websites, unless you choose such a background for a map.',
                            )}
                        </Fact>
                    </Part>
                    <Part title={t('Requests without an account')}>
                        <Fact>
                            {t(
                                'When you ask for access to a dataset without an account: your name, your email address, your language, what you write, the time and the terms that you accepted. The owner of the dataset sees that, except your language.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your name, address and language are removed some time after the owner has answered, after 30 days unless the institute chose a longer time. What you wrote and the answer stay until the dataset is deleted. A request that nobody answers ends after 90 days, and is removed after the same time.',
                            )}
                        </Fact>
                    </Part>
                    <Part title={t('Reports without an account')}>
                        <Fact>
                            {t(
                                'When you report a photo without an account: what you write, the time, and your email address with your language if you leave one. Those who decide about the report read what you write, but do not see your address.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your address is removed from the report as soon as someone has decided, and we send you one email about that. Until then it stays, or until the collection is deleted. If that email cannot be sent, it is kept with the address for some time, like other failed emails.',
                            )}
                        </Fact>
                    </Part>
                    <Part title={t('What leaves the system')}>
                        <Fact>
                            {t(
                                'Emails to you go through the mail server that the institute has chosen. While there is none, they are written to the log of the server instead.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'What you read with an AI assistant goes to the company that runs the assistant. Owners decide for each dataset whether assistants may read it. Public ones are open to them. The system knows an assistant only by the access token that it uses.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'If you choose OpenStreetMap, Satellite or Terrain as the background of a map, your browser loads it from the OpenStreetMap Foundation, Esri or OpenTopoMap. The one you choose learns which part of the world you look at, your network address, the kind of browser and its language, and the address of this system. Nothing goes there before you choose, and the choice is not remembered.',
                            )}
                        </Fact>
                        {ai && (
                            <Fact>
                                {ai.company === null
                                    ? t(
                                          'Drafts and searches by AI come from a server of the institute. Nothing leaves the institute for them.',
                                      )
                                    : t(
                                          'If you ask for a draft by AI, :name gets the title, the description, the keywords and the time covered of the dataset, and from its file the kind, the names of layers, columns and variables with their units and times, the coordinate system and the extent. It gets no rows, values or file names, and not who asked. It only learns about datasets that AI assistants may read.',
                                          { name: ai.company },
                                      )}
                            </Fact>
                        )}
                        {ai && ai.company !== null && (
                            <Fact>
                                {t(
                                    'If you ask the catalog a question, :name gets the question, the types of data and the date of today, and not who asked. The software does not keep the question.',
                                    { name: ai.company },
                                )}
                            </Fact>
                        )}
                    </Part>
                    <Part title={t('Changing and removing it')}>
                        <Fact>
                            {rich(
                                'On your :account you change your name and email address, unless they come from your institute.',
                                {
                                    account: <Link href="/account">{t('account page')}</Link>,
                                },
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'You can close your account there once you own no dataset or project any more. That deletes the account, your tokens and all access that you were given.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Your drafts of maps, stories and dashboards are deleted with the account. What you published goes to the owner of the project, whose name it then shows.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'These stay: the lines of the access log, without your name, except those about groups, new owners and administrators who gave a reason, which keep names and email addresses as they were. If you were an administrator, your name and email address also stay with the people you added to groups, and with their lines in the log.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'The lines about withheld or deleted photos also keep the name and email address of whoever did it.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'An email to you, or one that names you, that could not be sent is removed after the same time as an old invitation. Invitations to an address go at once when you change that address or close your account.',
                            )}
                        </Fact>
                        <Fact>
                            {t(
                                'Backups can still hold what was removed. The institute decides how long it keeps them.',
                            )}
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
