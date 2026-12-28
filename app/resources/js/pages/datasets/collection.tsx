import { Button, Callout, Heading, Link, Separator, Text } from '@fluxui-dev/react';
import { Head } from '@inertiajs/react';
import { useState } from 'react';

import CoveringProgress from '@/components/CoveringProgress';
import DatasetDetails, { type Details } from '@/components/DatasetDetails';
import DatasetFile, { type Latest } from '@/components/DatasetFile';
import Favourite from '@/components/Favourite';
import { FailedPhotos, UnplacedPhotos } from '@/components/PhotoLists';
import KeepOriginals, { type OriginalsEnding } from '@/components/KeepOriginals';
import PhotoMap from '@/components/PhotoMap';
import type { Storage } from '@/components/StorageUse';
import UnfinishedUploads, { type Unfinished } from '@/components/UnfinishedUploads';
import UploadForm from '@/components/UploadForm';
import WithdrawOrDelete from '@/components/WithdrawOrDelete';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { type Photos, photos as countOf } from '@/lib/photos';
import type { UploadLimit } from '@/lib/uploader';

interface Props {
    /** Nothing for those who keep no favourites. */
    is_favourite: boolean | null;
    dataset: { id: string; title: string; description: string; licence: string; owner: string } & Details;
    photos: Photos;
    keep_originals: boolean;
    originals_ending: OriginalsEnding | null;
    latest: Latest | null;
    /** Only the owner is told these two. */
    storage: Storage | null;
    unfinished: Unfinished[];
    upload_limit: UploadLimit;
}

/** A collection of photos, as its owner sees it. Nobody else can open one yet. */
export default function Collection({
    dataset,
    is_favourite,
    photos,
    keep_originals,
    originals_ending,
    latest,
    storage,
    unfinished,
    upload_limit,
}: Props) {
    const [placing, setPlacing] = useState<{ id: string; name: string } | null>(null);
    const hasPhotos = photos.placed + photos.unplaced.count > 0;

    return (
        <AppLayout>
            <Head title={dataset.title} />

            <div className="flex max-w-3xl flex-col gap-6">
                <div>
                    <Heading size="xl" level={1} className="wrap-anywhere">
                        {dataset.title}
                    </Heading>
                    <Text className="mt-2 wrap-anywhere">
                        {dataset.owner} · {dataset.licence}
                    </Text>
                    <Text className="mt-2">Only you can see this collection. Sharing photos is not possible yet.</Text>
                </div>

                {originals_ending && !keep_originals && (
                    <Callout variant="warning" heading={`Originals are deleted from ${day(originals_ending.from)}`}>
                        <Text>
                            Each one goes 30 days after its photo was checked. <Link href="#originals">Keep them</Link>
                        </Text>
                    </Callout>
                )}
                <CoveringProgress datasetId={dataset.id} photos={photos} />
                {hasPhotos && (
                    <div className="flex flex-col gap-3">
                        <Text>{countOf(photos.placed)} on the map</Text>
                        <PhotoMap
                            key={dataset.id}
                            datasetId={dataset.id}
                            revision={`${photos.changed_at}-${photos.placed}-${photos.waiting}`}
                            placing={placing}
                            onPlace={setPlacing}
                        />
                    </div>
                )}
                <UnplacedPhotos list={photos.unplaced} placing={placing?.id} onPlace={setPlacing} />
                <FailedPhotos list={photos.failed} />
                {latest?.status === 'ready' && leftOut(latest) && (
                    <Text className="wrap-anywhere">
                        From {latest.name}, {leftOut(latest)}.
                    </Text>
                )}

                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}
                <DatasetDetails details={dataset} />
                <div className="flex flex-wrap gap-3">
                    <Button href={`/datasets/${dataset.id}/edit`}>Edit details</Button>
                    <Button href={`/datasets/${dataset.id}/log`}>Access log</Button>
                    {is_favourite !== null && <Favourite datasetId={dataset.id} marked={is_favourite} />}
                </div>

                <Separator />
                {latest && latest.status !== 'ready' && (
                    <DatasetFile file={null} attachments={[]} latest={latest} isWithdrawn={false} />
                )}
                {latest?.status !== 'converting' ? (
                    <UploadForm
                        datasetId={dataset.id}
                        limit={upload_limit}
                        storage={storage}
                        unfinished={unfinished}
                        label={
                            hasPhotos ? 'Add another zip archive of JPEG photos' : 'Upload a zip archive of JPEG photos'
                        }
                        accept=".zip"
                    />
                ) : (
                    <UnfinishedUploads uploads={unfinished} canContinue={false} />
                )}
                <Separator />
                <KeepOriginals datasetId={dataset.id} isKept={keep_originals} ending={originals_ending} />
                <WithdrawOrDelete dataset={dataset} />
            </div>
        </AppLayout>
    );
}

/** What the newest archive held besides new photos, or an empty text. */
function leftOut({ duplicates, skipped }: Latest): string {
    return [
        duplicates && `${countOf(duplicates)} ${duplicates === 1 ? 'was' : 'were'} here already`,
        skipped && `${skipped} ${skipped === 1 ? 'file was' : 'files were'} left out for not being JPEG`,
    ]
        .filter(Boolean)
        .join(' and ');
}
