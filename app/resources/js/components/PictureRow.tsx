import { Badge, Heading, Text } from '@fluxui-dev/react';
import { Link } from '@inertiajs/react';

import MapPicture from '@/components/MapPicture';

/** One of a person's own projects or drafts in a list, opened with one tap. The rows look like those of `DatasetList`. */
export default function PictureRow({
    href,
    picture,
    title,
    badge,
    text,
}: {
    href: string;
    picture: string | null;
    title: string;
    badge: string;
    text: string;
}) {
    return (
        <li>
            <Link
                href={href}
                className="flex items-center gap-3 rounded-xl p-2 hover:bg-zinc-100 dark:hover:bg-zinc-700"
            >
                <MapPicture key={picture} src={picture} className="size-16 shrink-0 rounded-lg" />
                <div className="min-w-0 grow">
                    <div className="flex items-start justify-between gap-3">
                        <Heading className="min-w-0 wrap-anywhere">{title}</Heading>
                        <Badge size="sm">{badge}</Badge>
                    </div>
                    <Text className="wrap-anywhere">{text}</Text>
                </div>
            </Link>
        </li>
    );
}
