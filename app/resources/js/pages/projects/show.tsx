import { Button, Card, Heading, Separator, Text, type PaginationProps } from '@fluxui-dev/react';
import { Head, Link, usePage } from '@inertiajs/react';

import CopyField from '@/components/CopyField';
import Markdown from '@/components/Markdown';
import PagesOfList from '@/components/PagesOfList';
import PresentationCards from '@/components/PresentationCards';
import ProjectAbout from '@/components/ProjectAbout';
import Status from '@/components/Status';
import ProjectMembers, { type Member } from '@/components/ProjectMembers';
import ProjectSettings from '@/components/ProjectSettings';
import Waiting from '@/components/WaitingForReview';
import AppLayout from '@/layouts/AppLayout';
import type { ProjectAccess } from '@/lib/project';
import { t, tc } from '@/lib/i18n';
import type { PresentationEntry } from '@/lib/presentation';

interface Props {
    project: { id: string; name: string; access: ProjectAccess; owner: string; about: string };
    /** The one that the owner put first, if it is published here and this person may see it. */
    leading: PresentationEntry | null;
    /** The others that this person may see. */
    presentations: NonNullable<PaginationProps['paginator']> & { data: PresentationEntry[] };
    /** Those of this person that wait for a review before they are published here. */
    waiting: PresentationEntry[];
    /** What the owner can put first. */
    choices: PresentationEntry[];
    is_owner: boolean;
    /** Where other maps find its photos, if everyone may see some. */
    photos_address: string | null;
    datasets: {
        data: { id: string; title: string; owner: string }[];
        /** Only of those that this person may see. */
        total: number;
        prev_page_url: string | null;
        next_page_url: string | null;
    };
    members: Member[];
    groups: string[];
    /** How many maps, stories and dashboards are published in it. Only its owner is told. */
    published: number;
}

export default function Show({
    project,
    leading,
    presentations,
    choices,
    waiting,
    is_owner,
    photos_address,
    datasets,
    members,
    groups,
    published,
}: Props) {
    const { status } = usePage().props;
    const shown = [...(leading ? [leading] : []), ...presentations.data];

    return (
        <AppLayout>
            <Head title={project.name} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {project.name}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {is_owner ? t('Your project') : t('Project of :owner', { owner: project.owner })} ·{' '}
                        {tc(datasets.total, ':count dataset', ':count datasets')}
                    </Text>
                </div>

                {project.about && <Markdown text={project.about} />}

                <Waiting presentations={waiting} />

                {shown.length > 0 && (
                    <section className="flex flex-col gap-3" aria-labelledby="presentations">
                        <Heading size="lg" level={2} id="presentations">
                            {t('Maps, stories and dashboards')}
                        </Heading>
                        <PresentationCards presentations={shown} />
                        <PagesOfList of={presentations} name="shown" />
                    </section>
                )}

                <Heading size="lg" level={2}>
                    {t('Datasets')}
                </Heading>
                {datasets.data.length === 0 ? (
                    <Text>
                        {t('There are no datasets here that you can see.')}
                        {is_owner &&
                            ` ${t('To add one, open one of your datasets and choose Change under Project and access.')}`}
                    </Text>
                ) : (
                    <ul className="flex flex-col gap-3">
                        {datasets.data.map((dataset) => (
                            <li key={dataset.id}>
                                <Link href={`/datasets/${dataset.id}`} className="block">
                                    <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                                        <Heading className="wrap-anywhere">{dataset.title}</Heading>
                                        <Text className="wrap-anywhere">{dataset.owner}</Text>
                                    </Card>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}
                {(datasets.prev_page_url || datasets.next_page_url) && (
                    <div className="flex flex-wrap gap-3">
                        {datasets.prev_page_url && <Button href={datasets.prev_page_url}>{t('Newer')}</Button>}
                        {datasets.next_page_url && <Button href={datasets.next_page_url}>{t('Older')}</Button>}
                    </div>
                )}

                {photos_address && (
                    <>
                        <Separator />
                        <div className="flex flex-col gap-3">
                            <Heading size="lg" level={2}>
                                {t('Photos on other maps')}
                            </Heading>
                            <Text>
                                {t(
                                    'A map program such as QGIS, or a map on another website, can show the public photos of this project. Give it this address. The list holds the credit and licence of each photo.',
                                )}
                            </Text>
                            <CopyField label={t('Address of the list (GeoJSON)')} value={photos_address} />
                        </div>
                    </>
                )}

                {is_owner && (
                    <>
                        <Separator />
                        <details>
                            <summary className="cursor-pointer py-2 font-medium text-zinc-800 dark:text-white">
                                {t('Settings and members')}
                            </summary>
                            <div className="mt-4 flex flex-col gap-6">
                                <ProjectAbout project={project} choices={choices} leading={leading} />
                                <Separator />
                                <ProjectMembers projectId={project.id} members={members} groups={groups} />
                                <Separator />
                                <ProjectSettings project={project} published={published} />
                            </div>
                        </details>
                    </>
                )}
            </div>
        </AppLayout>
    );
}
