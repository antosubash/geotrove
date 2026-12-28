import { Button, Heading, Text } from '@fluxui-dev/react';
import { Head, router } from '@inertiajs/react';
import { useRef, useState } from 'react';

import { formats, msg, t, tc } from '@/lib/i18n';
import PhotoCheck, { type Leaving } from '@/components/PhotoCheck';
import AppLayout from '@/layouts/AppLayout';
import { type CheckedPhoto, type Counts, countsNow, groupOf, type Show } from '@/lib/checking';
import { named } from '@/lib/photos';

interface Props {
    dataset: { id: string; title: string; keep_originals: boolean };
    is_owner: boolean;
    show: Show;
    /** How many photos at the start of the list were stepped over. */
    skip: number;
    counts: Counts;
    photos: CheckedPhoto[];
}

const TABS: Record<Show, string> = { open: msg('To check'), checked: msg('Checked'), withheld: msg('Withheld') };

export default function Check({ dataset, is_owner, show, skip, counts, photos: given }: Props) {
    const [photos, setPhotos] = useState(() => named(given));
    const check = useRef<Leaving>(null);
    const now = countsNow(counts, given, photos);
    const addressOf = (show: Show, skip = 0) =>
        `/datasets/${dataset.id}/check?${new URLSearchParams({ show, skip: String(skip) })}`;

    // Those of this list that are still in it come before the next ones.
    const stepped = skip + photos.filter((photo) => groupOf(photo) === show).length;
    const left = now[show] - stepped;

    return (
        <AppLayout>
            <Head title={t('Check the photos of :title', { title: dataset.title })} />

            <div className="flex max-w-3xl flex-col gap-5">
                <div>
                    <Heading size="xl" level={1}>
                        {t('Check the photos')}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {dataset.title}.{' '}
                        {t(
                            'Look for faces, number plates and anything else that others must not see. The most doubtful photos come first, with the doubtful places marked.',
                        )}
                    </Text>
                    {!dataset.keep_originals && (
                        <Text size="sm" className="mt-2">
                            {is_owner
                                ? t(
                                      'The original of a photo is deleted 30 days after the check, unless you choose to keep the originals on the page of the collection.',
                                  )
                                : t(
                                      'The original of a photo is deleted 30 days after the check, unless the owner keeps the originals on the page of the collection.',
                                  )}
                        </Text>
                    )}
                </div>
                <nav aria-label={t('Photos')} className="flex flex-wrap gap-2">
                    {(Object.keys(TABS) as Show[]).map((tab) => (
                        <Button
                            key={tab}
                            size="sm"
                            variant={tab === show ? 'filled' : 'ghost'}
                            aria-current={tab === show ? 'page' : undefined}
                            href={addressOf(tab)}
                            onClick={(event: React.MouseEvent) => {
                                if (event.ctrlKey || event.metaKey || event.shiftKey) return;
                                // Without a wait, the list would lack what is only just being stored.
                                event.preventDefault();
                                const go = () => router.visit(addressOf(tab));
                                check.current?.leave(go, go);
                            }}
                        >
                            {t(TABS[tab])} {now[tab].toLocaleString(formats())}
                        </Button>
                    ))}
                </nav>
                {now.waiting > 0 && (
                    <Text size="sm">
                        {tc(
                            now.waiting,
                            ':count photo still waits to be covered, and can be checked after that.',
                            ':count photos still wait to be covered, and can be checked after that.',
                        )}
                    </Text>
                )}

                <PhotoCheck
                    ref={check}
                    canDelete={is_owner}
                    photos={photos}
                    onChange={setPhotos}
                    end={(leave) => (
                        <div className="flex flex-col items-start gap-4">
                            <Text>{endOf(show, stepped, left)}</Text>
                            <div className="flex flex-wrap gap-3">
                                {left > 0 && (
                                    <Button
                                        variant="primary"
                                        // The next list must not hold what is only just being stored.
                                        onClick={() => leave(() => router.visit(addressOf(show, stepped)))}
                                    >
                                        {t('Next photos')}
                                    </Button>
                                )}
                                {left <= 0 && stepped > 0 && (
                                    <Button onClick={() => leave(() => router.visit(addressOf(show)))}>
                                        {t('Start again')}
                                    </Button>
                                )}
                                <Button href={`/datasets/${dataset.id}`} variant="ghost">
                                    {t('Back to the collection')}
                                </Button>
                            </div>
                        </div>
                    )}
                />
            </div>
        </AppLayout>
    );
}

/** What to say after the last photo of a list. */
function endOf(show: Show, stepped: number, left: number): string {
    if (left > 0) return tc(left, ':count more photo follows.', ':count more photos follow.');
    if (show !== 'open') return stepped > 0 ? t('That was the last one.') : t('There are none.');

    return stepped > 0
        ? tc(stepped, ':count photo still has to be checked.', ':count photos still have to be checked.')
        : t('There is no photo left to check.');
}
