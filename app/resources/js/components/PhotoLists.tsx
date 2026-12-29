import { Button, Callout, Heading, Text } from '@fluxui-dev/react';

import { router } from '@inertiajs/react';
import { useRef, useState } from 'react';

import { t, tc } from '@/lib/i18n';
import DeletePhoto, { deleteNow } from '@/components/DeletePhoto';
import ReportPhoto from '@/components/ReportPhoto';
import type { ReportForm } from '@/lib/reports';
import { decide } from '@/lib/checking';
import { addressOf, named, type PhotoList, takenAt } from '@/lib/photos';

interface UnplacedProps {
    list: PhotoList;
    placing: string | undefined;
    /** Only for those who may give a photo a place. */
    onPlace?: (photo: { id: string; name: string }) => void;
    reportForm: ReportForm | null;
}

/** The photos without a place. */
export function UnplacedPhotos({ list, placing, onPlace, reportForm }: UnplacedProps) {
    const rows = useRef<HTMLUListElement>(null);
    if (list.count === 0) {
        return null;
    }

    return (
        <section className="flex flex-col gap-3">
            <Heading size="lg" level={2}>
                {t('Without a place')}
            </Heading>
            <Text>
                {tc(
                    list.count,
                    ':count photo did not say where it was taken.',
                    ':count photos did not say where they were taken.',
                )}
                {list.count > list.photos.length &&
                    ` ${t('Here are the first :count.', { count: list.photos.length })}`}
            </Text>
            <ul ref={rows} tabIndex={-1} className="outline-none divide-y divide-zinc-200 dark:divide-zinc-700">
                {named(list.photos).map((photo) => (
                    <li key={photo.id} className="flex items-center gap-4 py-3">
                        <a
                            href={addressOf(photo, 'full')}
                            target="_blank"
                            rel="noreferrer"
                            aria-label={t('Open :name', { name: photo.name })}
                            className="shrink-0"
                        >
                            <img
                                src={addressOf(photo, 'small')}
                                alt=""
                                loading="lazy"
                                className="size-16 rounded-md bg-zinc-100 object-cover dark:bg-zinc-800"
                            />
                        </a>
                        <div className="min-w-0 grow">
                            <Text variant="strong" className="wrap-anywhere">
                                {photo.name}
                            </Text>
                            {photo.taken_at && <Text size="sm">{takenAt(photo.taken_at)}</Text>}
                        </div>
                        {onPlace && (
                            <Button
                                size="sm"
                                disabled={placing === photo.id}
                                aria-label={t('Place :name on the map', { name: photo.name })}
                                onClick={() => onPlace(photo)}
                            >
                                {t('Place')}
                            </Button>
                        )}
                        {reportForm && (
                            <ReportPhoto
                                photo={photo}
                                form={reportForm}
                                // With its last photo, the list goes too.
                                focusAfter={() =>
                                    list.count > 1
                                        ? rows.current
                                        : document.querySelector<HTMLElement>('.maplibregl-canvas')
                                }
                                onReported={() => router.reload({ only: ['photos'] })}
                            />
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}

/** The photos that could not be read or covered, with the reason of each. */
export function FailedPhotos({ list }: { list: PhotoList }) {
    const rows = useRef<HTMLUListElement>(null);
    if (list.count === 0) {
        return null;
    }

    return (
        <Callout
            variant="warning"
            heading={tc(list.count, ':count photo could not be used', ':count photos could not be used')}
        >
            <ul ref={rows} tabIndex={-1} className="flex flex-col gap-1 outline-none">
                {named(list.photos).map((photo) => (
                    <li key={photo.id} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
                        <Text className="min-w-0 wrap-anywhere">
                            {photo.name}: {photo.reason}
                        </Text>
                        {/* Without a copy it could not even be read. */}
                        {photo.run && <TryAgain id={photo.id} name={photo.name} run={photo.run} />}
                        <DeletePhoto
                            name={photo.name}
                            focusAfter={() => rows.current}
                            onDelete={async () => {
                                await deleteNow(photo);
                                router.reload({ only: ['photos', 'uploads.storage'] });
                            }}
                        />
                    </li>
                ))}
            </ul>
            {list.count > list.photos.length && (
                <Text>{t('These are the first :count.', { count: list.photos.length })}</Text>
            )}
        </Callout>
    );
}

function TryAgain({ id, name, run }: { id: string; name: string; run: string }) {
    const [isSending, setIsSending] = useState(false);
    const [problem, setProblem] = useState('');
    const send = async () => {
        setIsSending(true);
        setProblem('');
        try {
            await decide({ id, run }, []);
            router.reload({ only: ['photos'] });
        } catch (error) {
            setProblem(error instanceof Error ? error.message : t('It could not be sent.'));
        }
        setIsSending(false);
    };

    return (
        <>
            <Button
                size="sm"
                aria-label={t('Try to cover :name again', { name })}
                loading={isSending}
                onClick={() => void send()}
            >
                {t('Try again')}
            </Button>
            {problem && (
                <Text role="alert" className="w-full">
                    {problem}
                </Text>
            )}
        </>
    );
}
