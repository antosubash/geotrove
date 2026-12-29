import { Heading, Link, Text } from '@fluxui-dev/react';

import DatasetKindBadge, { type DatasetKind } from '@/components/DatasetKindBadge';
import type { Dataset, Project } from '@/lib/dataset-page';
import { rich } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';

interface Props {
    dataset: Pick<Dataset, 'title' | 'owner' | 'licence'>;
    project: Project;
    kind?: DatasetKind | null;
}

export default function Header({ dataset, project, kind }: Props) {
    return (
        <div>
            <Heading size="xl" level={1} className="wrap-anywhere">
                {dataset.title}
            </Heading>
            <div className="mt-2 flex flex-wrap items-center gap-2">
                {kind && <DatasetKindBadge kind={kind} />}
                <Text className="wrap-anywhere">
                    {dataset.owner} · {licenceName(dataset.licence)}
                </Text>
            </div>
            {project && (
                <Text className="mt-1 wrap-anywhere">
                    {rich('Part of :project', {
                        project: <Link href={`/projects/${project.id}`}>{project.name}</Link>,
                    })}
                </Text>
            )}
        </div>
    );
}
