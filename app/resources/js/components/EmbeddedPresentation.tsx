import { Heading, Link } from '@/components/ui';

import PresentationBody, { type BodyProps } from '@/components/PresentationBody';
import type { PresentationKind } from '@/lib/presentation';

export interface EmbeddedPresentationPage extends Pick<BodyProps, 'content' | 'sources' | 'maps' | 'photos'> {
    presentation: { id: string; kind: PresentationKind };
    title: string;
    link: string;
}

/** A map, a story or a dashboard with the readers' components, and a way to its own page. */
export default function EmbeddedPresentation({ presentation, title, link, ...body }: EmbeddedPresentationPage) {
    return (
        <main className="flex min-h-dvh flex-col gap-4 p-3">
            <Heading size="lg" level={1} className="wrap-anywhere">
                {/* As heavy as the heading that it is. */}
                <Link href={link} target="_blank" rel="noopener" className="font-bold">
                    {title}
                </Link>
            </Heading>
            <PresentationBody readAt={`/presentations/${presentation.id}`} kind={presentation.kind} {...body} />
        </main>
    );
}
