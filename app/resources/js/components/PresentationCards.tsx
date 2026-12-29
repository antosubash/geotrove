import { Badge, Card, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import { t } from '@/lib/i18n';
import { kindNames, type PresentationEntry } from '@/lib/presentation';

/** Maps, stories and dashboards, each opened with one tap. */
export default function PresentationCards({ presentations }: { presentations: PresentationEntry[] }) {
    return (
        <ul className="flex flex-col gap-3">
            {presentations.map((entry) => (
                <li key={entry.id}>
                    <Link href={`/presentations/${entry.id}`} className="block">
                        <Card size="sm" className="hover:bg-zinc-50 dark:hover:bg-zinc-700">
                            <div className="flex items-start justify-between gap-4">
                                <Heading className="min-w-0 wrap-anywhere">{entry.title}</Heading>
                                <Badge size="sm">{t(kindNames[entry.kind])}</Badge>
                            </div>
                            {entry.summary && <Text className="line-clamp-3 wrap-anywhere">{entry.summary}</Text>}
                        </Card>
                    </Link>
                </li>
            ))}
        </ul>
    );
}
