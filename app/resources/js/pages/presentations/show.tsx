import { Button, Heading, Link, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import Status from '@/components/Status';
import TakeDown from '@/components/TakeDown';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { t } from '@/lib/i18n';
import type { PresentationKind } from '@/lib/presentation';

interface Props {
    presentation: {
        id: string;
        kind: PresentationKind;
        author: string;
        published_at: string;
        project: { id: string; name: string } | null;
    };
    /** Only what this reader may see. Nothing says that more was there. */
    content: { title: string; summary: string };
    sources: { version_id: string; dataset_id: string; title: string; number: number }[];
    is_author: boolean;
    can_take_down: boolean;
}

/** What is published, for its readers. */
export default function Show({ presentation, content, sources, is_author, can_take_down }: Props) {
    const { status } = usePage().props;
    const { project } = presentation;

    return (
        <AppLayout>
            <Head title={content.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <Status message={status} />

                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {content.title}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {t('By :author, :date', { author: presentation.author, date: day(presentation.published_at) })}
                        {project && (
                            <>
                                {' · '}
                                <Link href={`/projects/${project.id}`}>{project.name}</Link>
                            </>
                        )}
                    </Text>
                </div>
                {content.summary && <Text className="wrap-anywhere whitespace-pre-wrap">{content.summary}</Text>}

                {sources.length > 0 && (
                    <section className="flex flex-col gap-3">
                        <Heading size="lg" level={2}>
                            {t('Datasets')}
                        </Heading>
                        <ul className="flex flex-col gap-2">
                            {sources.map((source) => (
                                <li key={source.version_id}>
                                    <Text className="wrap-anywhere">
                                        <Link href={`/datasets/${source.dataset_id}`}>{source.title}</Link> (
                                        {t('Version :number', { number: source.number })})
                                    </Text>
                                </li>
                            ))}
                        </ul>
                    </section>
                )}

                {(is_author || can_take_down) && (
                    <div className="flex flex-wrap gap-3">
                        {is_author && (
                            <Button href={`/presentations/${presentation.id}/edit`}>{t('Your draft')}</Button>
                        )}
                        {can_take_down && <TakeDown id={presentation.id} isAuthor={is_author} />}
                    </div>
                )}
            </div>
        </AppLayout>
    );
}
