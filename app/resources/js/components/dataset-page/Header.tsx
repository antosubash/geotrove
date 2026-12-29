import { Heading, Link, Text } from '@fluxui-dev/react';

import type { Dataset, Project } from '@/lib/dataset-page';
import { rich } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';

interface Props {
    dataset: Pick<Dataset, 'title' | 'owner' | 'licence'>;
    project: Project;
}

export default function Header({ dataset, project }: Props) {
    return (
        <div>
            <Heading size="xl" level={1} className="wrap-anywhere">
                {dataset.title}
            </Heading>
            <Text className="mt-2 wrap-anywhere">
                {dataset.owner} · {licenceName(dataset.licence)}
            </Text>
            {project && (
                <Text className="wrap-anywhere">
                    {rich('Part of :project', {
                        project: <Link href={`/projects/${project.id}`}>{project.name}</Link>,
                    })}
                </Text>
            )}
        </div>
    );
}
