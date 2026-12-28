import { Button, Card, Heading, Separator, Text } from '@fluxui-dev/react';
import { Head, Link, usePage } from '@inertiajs/react';

import CopyField from '@/components/CopyField';
import Status from '@/components/Status';
import ProjectMembers, { type Member } from '@/components/ProjectMembers';
import ProjectSettings from '@/components/ProjectSettings';
import AppLayout from '@/layouts/AppLayout';
import type { ProjectAccess } from '@/lib/project';

interface Props {
    project: { id: string; name: string; access: ProjectAccess; owner: string };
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
}

export default function Show({ project, is_owner, photos_address, datasets, members, groups }: Props) {
    const { status } = usePage().props;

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
                        {is_owner ? 'Your project' : `Project of ${project.owner}`} · {count(datasets.total)}
                    </Text>
                </div>

                {datasets.data.length === 0 ? (
                    <Text>
                        There are no datasets here that you can see.
                        {is_owner &&
                            ' To add one, open one of your datasets and choose Change under Project and access.'}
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
                        {datasets.prev_page_url && <Button href={datasets.prev_page_url}>Newer</Button>}
                        {datasets.next_page_url && <Button href={datasets.next_page_url}>Older</Button>}
                    </div>
                )}

                {photos_address && (
                    <>
                        <Separator />
                        <div className="flex flex-col gap-3">
                            <Heading size="lg" level={2}>
                                Photos on other maps
                            </Heading>
                            <Text>
                                A map program such as QGIS, or a map on another website, can show the public photos of
                                this project. Give it this address. The list holds the credit and licence of each photo.
                            </Text>
                            <CopyField label="Address of the list (GeoJSON)" value={photos_address} />
                        </div>
                    </>
                )}

                {is_owner && (
                    <>
                        <Separator />
                        <ProjectMembers projectId={project.id} members={members} groups={groups} />
                        <Separator />
                        <ProjectSettings project={project} />
                    </>
                )}
            </div>
        </AppLayout>
    );
}

function count(datasets: number): string {
    return datasets === 1 ? '1 dataset' : `${datasets} datasets`;
}
