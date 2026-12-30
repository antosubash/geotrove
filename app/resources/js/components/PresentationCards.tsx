import { Badge, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import MapPicture from '@/components/MapPicture';
import { t } from '@/lib/i18n';
import { kindNames, type PresentationEntry } from '@/lib/presentation';

/** Maps, stories and dashboards, each opened with one tap. The rows look like those of `DatasetList`. */
export default function PresentationCards({
    presentations,
    leads = false,
}: {
    presentations: PresentationEntry[];
    /** The first gets a large picture. */
    leads?: boolean;
}) {
    return (
        <ul className="-mx-2 flex flex-col gap-1">
            {presentations.map((entry, index) => {
                const isLarge = leads && index === 0;

                return (
                    <li key={entry.id}>
                        <Link
                            href={`/presentations/${entry.id}`}
                            className={`flex gap-3 rounded-xl p-2 hover:bg-zinc-100 dark:hover:bg-zinc-700 ${isLarge ? 'flex-col sm:flex-row' : 'items-center'}`}
                        >
                            <MapPicture
                                key={entry.picture}
                                src={entry.picture}
                                className={
                                    isLarge ? 'h-48 w-full shrink-0 rounded-xl sm:w-64' : 'size-16 shrink-0 rounded-lg'
                                }
                            />
                            <div className="min-w-0 grow">
                                <div className="flex items-start justify-between gap-3">
                                    <Heading size={isLarge ? 'lg' : 'base'} className="min-w-0 wrap-anywhere">
                                        {entry.title}
                                    </Heading>
                                    <Badge size="sm">{t(kindNames[entry.kind])}</Badge>
                                </div>
                                {entry.summary && (
                                    <Text className={`wrap-anywhere ${isLarge ? 'line-clamp-3' : 'line-clamp-2'}`}>
                                        {entry.summary}
                                    </Text>
                                )}
                            </div>
                        </Link>
                    </li>
                );
            })}
        </ul>
    );
}
