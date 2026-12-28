import { Button, Callout, Heading, Link, Separator, Text } from '@fluxui-dev/react';
import { Head, usePage } from '@inertiajs/react';

import AssistantAccess from '@/components/AssistantAccess';
import ContactOwner from '@/components/ContactOwner';
import CopyLink from '@/components/CopyLink';
import DatasetDetails, { type Details } from '@/components/DatasetDetails';
import DatasetFile, { type Attachment, type Latest, type ReadyFile } from '@/components/DatasetFile';
import DatasetMap from '@/components/DatasetMap';
import Favourite from '@/components/Favourite';
import FileFacts from '@/components/FileFacts';
import Fold from '@/components/Fold';
import Openness, { type SeenBy } from '@/components/Openness';
import ReleaseVersion from '@/components/ReleaseVersion';
import Sharing, { type Grant, type Invitation } from '@/components/Sharing';
import type { Storage } from '@/components/StorageUse';
import UnfinishedUploads, { type Unfinished } from '@/components/UnfinishedUploads';
import UploadForm from '@/components/UploadForm';
import Versions, { AboutVersion, versionPath } from '@/components/Versions';
import type { OpenVersion } from '@/components/WhatOpens';
import WithdrawOrDelete from '@/components/WithdrawOrDelete';
import Withdrawn, { type Withdrawal } from '@/components/Withdrawn';
import AppLayout from '@/layouts/AppLayout';
import { citation } from '@/lib/cite';
import { formats, rich, t } from '@/lib/i18n';
import { offersUpload } from '@/lib/offers-upload';
import type { MapVersion } from '@/lib/dataset-map';
import type { AgreedAccess } from '@/lib/project';
import type { UploadLimit } from '@/lib/uploader';
import type { ShownVersion, Version } from '@/lib/version';
import { licenceName } from '@/lib/licence';

interface Props {
    dataset: {
        id: string;
        title: string;
        description: string;
        licence: string;
        owner: string;
        /** Only the owner is told. */
        open_to_assistants: boolean | null;
    } & Details;
    is_owner: boolean;
    can_edit: boolean;
    /** Nothing for those who keep no favourites, such as guests. */
    is_favourite: boolean | null;
    /** Whether this person can send the owner a message. */
    can_contact: boolean;
    /** Only for those who may open its page. */
    project: { id: string; name: string } | null;
    /** Only the owner is told. */
    seen_by: SeenBy | null;
    /** What the owner agreed to, which the project may still narrow. Only the owner is told. */
    agreed_access: AgreedAccess | null;
    public_from: string | null;
    /** For an administrator who gave a reason to see the dataset: when their hour ends. */
    opened_until: string | null;
    file: ReadyFile | null;
    /** The newest released one, or the one that the address names. */
    version: ShownVersion | null;
    versions: Version[];
    /** What a release opens, if this version waits for one and the visitor may give it. */
    to_release: OpenVersion | null;
    /** Set when this version was taken back. Only those who may edit the dataset are then given it. */
    withdrawn: Withdrawal | null;
    attachments: Attachment[];
    map: MapVersion | null;
    latest: Latest | null;
    /** What the owner stores altogether. Only the owner is told. */
    storage: Storage | null;
    /** Only those who may edit the dataset are told. */
    unfinished: Unfinished[];
    upload_limit: UploadLimit;
    grants: Grant[];
    groups: string[];
    invitations: Invitation[];
}

export default function Show({
    dataset,
    is_owner,
    can_edit,
    is_favourite,
    can_contact,
    project,
    seen_by,
    agreed_access,
    public_from,
    opened_until,
    file,
    version,
    versions,
    to_release,
    withdrawn,
    attachments,
    map,
    latest,
    storage,
    unfinished,
    upload_limit,
    grants,
    groups,
    invitations,
}: Props) {
    const {
        url,
        props: { name: platform },
    } = usePage();
    const canUpload = can_edit && offersUpload(latest?.status);
    const newestReleased = versions.find((version) => version.released_at);
    const isOlder = !!version && !!newestReleased && version.number < newestReleased.number;
    // An older one that was never released is not worth a notice: a newer one took its place.
    const waiting = versions[0]?.released_at || versions[0]?.withdrawn_at ? undefined : versions[0];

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

                {opened_until && (
                    <Callout
                        variant="warning"
                        heading={t('Open to you as an administrator until :time', {
                            time: new Date(opened_until).toLocaleTimeString(formats(), { timeStyle: 'short' }),
                        })}
                    >
                        <Text>{t('Its owner knows your name and reason, and sees what you open and download.')}</Text>
                    </Callout>
                )}
                {isOlder && version && newestReleased && (
                    <Callout heading={t('This is version :number. There is a newer one.', { number: version.number })}>
                        <Text>
                            <Link href={`/datasets/${dataset.id}`}>
                                {t('Open version :number', { number: newestReleased.number })}
                            </Link>
                        </Text>
                    </Callout>
                )}
                {waiting && waiting.number !== version?.number && (
                    <Callout
                        variant="warning"
                        heading={t('Version :number waits for its release', { number: waiting.number })}
                    >
                        <Text>
                            {t('Others do not see it yet.')}{' '}
                            <Link href={versionPath(dataset.id, waiting)}>
                                {t('Check and release version :number', { number: waiting.number })}
                            </Link>
                        </Text>
                    </Callout>
                )}
                {version && to_release && (
                    <ReleaseVersion version={version} contents={to_release} isOlder={isOlder} canWithdraw={is_owner} />
                )}

                {version && withdrawn && (
                    <Withdrawn withdrawal={withdrawn} number={version.number} versionId={file?.id} canUndo={is_owner} />
                )}
                <DatasetFile
                    file={file}
                    attachments={attachments}
                    latest={latest}
                    isWithdrawn={withdrawn !== null}
                    canUpload={canUpload}
                />
                {map && <DatasetMap key={map.version_id} version={map} />}
                {(file?.has_table || (map && can_edit)) && (
                    <div className="flex flex-wrap gap-3">
                        {file?.has_table && (
                            <Button href={`/versions/${file.id}/rows`}>{t('Look at the table')}</Button>
                        )}
                        {map && can_edit && (
                            <Button href={`/versions/${map.version_id}/style`}>{t('Edit map style')}</Button>
                        )}
                    </div>
                )}

                {dataset.description && (
                    <Text className="whitespace-pre-line wrap-anywhere">{dataset.description}</Text>
                )}

                <div className="flex flex-wrap gap-3">
                    {can_edit && <Button href={`/datasets/${dataset.id}/edit`}>{t('Edit details')}</Button>}
                    {is_favourite !== null && <Favourite datasetId={dataset.id} marked={is_favourite} />}
                    {can_contact && <ContactOwner datasetId={dataset.id} owner={dataset.owner} />}
                    {/* Last, so that what it says after copying moves nothing. */}
                    <CopyLink path={url.split('?')[0]!} />
                </div>

                {/* With no version there is at most a line or two, which needs no folding. */}
                {version ? (
                    <Fold label={t('Details, citation and versions')}>
                        <DatasetDetails details={dataset} />
                        {file && <FileFacts file={file} />}
                        <AboutVersion version={version} citation={citation(dataset, version, platform)} />
                        {versions.length > 1 && (
                            <Versions datasetId={dataset.id} versions={versions} current={version.number} />
                        )}
                    </Fold>
                ) : (
                    <DatasetDetails details={dataset} />
                )}
                {canUpload ? (
                    // Open while there is no file yet, or one has not arrived, or the last one could not be converted.
                    <Fold
                        label={t('Upload a corrected file')}
                        open={!file || unfinished.length > 0 || latest?.status === 'failed'}
                    >
                        <UploadForm
                            datasetId={dataset.id}
                            limit={upload_limit}
                            storage={storage}
                            unfinished={unfinished}
                            isCorrection={newestReleased !== undefined}
                        />
                    </Fold>
                ) : (
                    <UnfinishedUploads uploads={unfinished} canContinue={false} />
                )}

                {is_owner && (
                    <>
                        <Separator />
                        <Openness
                            datasetId={dataset.id}
                            seenBy={seen_by ?? 'nobody'}
                            agreed={agreed_access}
                            publicFrom={public_from}
                        />
                        <Separator />
                        <Fold label={t('Share with people')}>
                            <Sharing datasetId={dataset.id} grants={grants} groups={groups} invitations={invitations} />
                        </Fold>
                        <Separator />
                        <AssistantAccess datasetId={dataset.id} open={dataset.open_to_assistants ?? false} />
                        <Separator />
                        <Fold label={withdrawn || !version?.released_at ? t('Delete') : t('Withdraw or delete')}>
                            <WithdrawOrDelete
                                dataset={dataset}
                                versionId={withdrawn || !version?.released_at ? undefined : file?.id}
                                number={version?.number}
                            />
                        </Fold>
                    </>
                )}
            </div>
        </AppLayout>
    );
}
