import { Button, Callout, Heading, Link, Separator, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';
import { useState } from 'react';

import { rich, t, tc } from '@/lib/i18n';
import ContactOwner from '@/components/ContactOwner';
import CopyLink from '@/components/CopyLink';
import CoveringProgress from '@/components/CoveringProgress';
import DatasetDetails, { type Details } from '@/components/DatasetDetails';
import DatasetFile, { type Latest } from '@/components/DatasetFile';
import Favourite from '@/components/Favourite';
import Fold from '@/components/Fold';
import Openness, { type SeenBy } from '@/components/Openness';
import { FailedPhotos, UnplacedPhotos } from '@/components/PhotoLists';
import KeepOriginals, { type OriginalsEnding } from '@/components/KeepOriginals';
import PhotoMap from '@/components/PhotoMap';
import Sharing, { type Grant, type Invitation } from '@/components/Sharing';
import UnfinishedUploads from '@/components/UnfinishedUploads';
import UploadForm from '@/components/UploadForm';
import WaitsForYou from '@/components/WaitsForYou';
import WithdrawOrDelete from '@/components/WithdrawOrDelete';
import AppLayout from '@/layouts/AppLayout';
import { day } from '@/lib/day';
import { licenceName } from '@/lib/licence';
import type { Photos } from '@/lib/photos';
import type { AgreedAccess, Offered } from '@/lib/project';
import type { Review } from '@/lib/reviews';
import type { ReportForm } from '@/lib/reports';
import type { Totals } from '@/lib/usage';
import UsageTotals from '@/components/UsageTotals';
import type { Uploads } from '@/lib/dataset-page';

interface Props {
    /** Nothing for those who keep no favourites. */
    is_favourite: boolean | null;
    /** Whether this person can send the owner a message. */
    can_contact: boolean;
    /** Nothing for those who check the photos. */
    report_form: ReportForm | null;
    /** How many reports about photos this person has to decide about here. */
    reports: number;
    /** Whether this person decides whether everyone gets it. */
    reviews: boolean;
    /** What the owner has last sent for a review. Only they are told. */
    review: Review | null;
    usage: Totals;
    dataset: { id: string; title: string; description: string; licence: string; owner: string } & Details;
    is_owner: boolean;
    can_edit: boolean;
    /** Those that the visitor may see. */
    photos: Photos;
    /** Only the owner is told these two. */
    keep_originals: boolean | null;
    originals_ending: OriginalsEnding | null;
    uploads: Uploads;
    /** Only for those who may open its page. */
    project: { id: string; name: string } | null;
    /** Only the owner is told these. */
    seen_by: SeenBy | null;
    agreed_access: AgreedAccess | null;
    public_from: string | null;
    on_request: Offered | null;
    grants: Grant[];
    groups: string[];
    invitations: Invitation[];
}

/** A collection of photos. Others than its owner and editors see only the photos that are checked. */
export default function Collection({
    dataset,
    is_owner,
    can_edit,
    is_favourite,
    can_contact,
    report_form,
    reports,
    reviews,
    review,
    usage,
    photos,
    keep_originals,
    originals_ending,
    uploads,
    project,
    seen_by,
    agreed_access,
    public_from,
    on_request,
    grants,
    groups,
    invitations,
}: Props) {
    const { url } = usePage();
    const { latest, unfinished } = uploads;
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

                {originals_ending && !keep_originals && (
                    <Callout
                        variant="warning"
                        heading={t('Originals are deleted from :date', { date: day(originals_ending.from) })}
                    >
                        <Text>
                            {t('Each one goes 30 days after its photo was checked.')}{' '}
                            <Link href="#originals">{t('Keep them')}</Link>
                        </Text>
                    </Callout>
                )}
                {reviews && <WaitsForYou />}
                {reports > 0 && (
                    <Callout
                        variant="warning"
                        heading={tc(reports, ':count report waits for you', ':count reports wait for you')}
                    >
                        <Text>
                            {t(
                                'Other people have reported photos of this collection. Some of these photos may be hidden until you decide.',
                            )}{' '}
                            <Link href={`/reports?dataset=${dataset.id}`}>{t('See the reports')}</Link>
                        </Text>
                    </Callout>
                )}
                {can_edit && <CoveringProgress datasetId={dataset.id} photos={photos} isOwner={is_owner} />}
                {!hasPhotos && !is_owner && (
                    <Text>
                        {can_edit
                            ? t(
                                  'There are no photos yet. New ones appear here once faces and number plates are covered.',
                              )
                            : t('There are no photos to see yet.')}
                    </Text>
                )}
                {hasPhotos && (
                    <div className="flex flex-col gap-3">
                        <Text>{tc(photos.placed, ':count photo on the map', ':count photos on the map')}</Text>
                        <PhotoMap
                            key={dataset.id}
                            datasetId={dataset.id}
                            revision={`${photos.changed_at}-${photos.placed}-${photos.waiting}`}
                            placing={placing}
                            onPlace={setPlacing}
                            canEdit={can_edit}
                            reportForm={report_form}
                            isOwner={is_owner}
                        />
                    </div>
                )}
                <UnplacedPhotos
                    list={photos.unplaced}
                    placing={placing?.id}
                    onPlace={can_edit ? setPlacing : undefined}
                    reportForm={report_form}
                />
                <FailedPhotos list={photos.failed} />
                {latest?.status === 'ready' && leftOut(latest) && (
                    <Text className="wrap-anywhere">
                        {t('From :name, :what.', { name: latest.name, what: leftOut(latest) })}
                    </Text>
                )}

                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}
                <DatasetDetails details={dataset} />
                <div className="flex flex-wrap gap-3">
                    {can_edit && <Button href={`/datasets/${dataset.id}/edit`}>{t('Edit details')}</Button>}
                    {is_favourite !== null && <Favourite datasetId={dataset.id} marked={is_favourite} />}
                    {can_contact && <ContactOwner datasetId={dataset.id} owner={dataset.owner} />}
                    {/* Last, so that what it says after copying moves nothing. */}
                    <CopyLink path={url.split('?')[0]!} />
                </div>
                <UsageTotals datasetId={dataset.id} usage={usage} />

                {can_edit && (
                    <>
                        <Separator />
                        {latest && latest.status !== 'ready' && (
                            <DatasetFile file={null} attachments={[]} latest={latest} isWithdrawn={false} />
                        )}
                        {latest?.status !== 'converting' ? (
                            <UploadForm
                                datasetId={dataset.id}
                                limit={uploads.limit}
                                storage={uploads.storage}
                                unfinished={unfinished}
                                label={
                                    hasPhotos
                                        ? t('Add another zip archive of JPEG photos')
                                        : t('Upload a zip archive of JPEG photos')
                                }
                                accept=".zip"
                            />
                        ) : (
                            <UnfinishedUploads uploads={unfinished} canContinue={false} />
                        )}
                    </>
                )}
                {is_owner && (
                    <>
                        <Separator />
                        <Openness
                            datasetId={dataset.id}
                            seenBy={seen_by ?? 'nobody'}
                            agreed={agreed_access}
                            publicFrom={public_from}
                            onRequest={on_request}
                            review={review}
                            isCollection
                        />
                        <Separator />
                        <Fold label={t('Share with people')}>
                            <Sharing
                                datasetId={dataset.id}
                                grants={grants}
                                groups={groups}
                                invitations={invitations}
                                isCollection
                            />
                        </Fold>
                        <Separator />
                        <KeepOriginals
                            datasetId={dataset.id}
                            isKept={keep_originals ?? false}
                            ending={originals_ending}
                        />
                        <WithdrawOrDelete dataset={dataset} isCollection />
                    </>
                )}
            </div>
        </AppLayout>
    );
}

/** What the newest archive held besides new photos, or an empty text. */
function leftOut({ duplicates, skipped }: Latest): string {
    return [
        duplicates && tc(duplicates, ':count photo was here already', ':count photos were here already'),
        skipped &&
            tc(skipped, ':count file was left out for not being JPEG', ':count files were left out for not being JPEG'),
    ]
        .filter(Boolean)
        .join(` ${t('and')} `);
}
