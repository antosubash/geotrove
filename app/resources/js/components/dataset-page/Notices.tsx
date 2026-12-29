import { Callout, Link, Text } from '@fluxui-dev/react';

import ReleaseVersion from '@/components/ReleaseVersion';
import ReviewState from '@/components/ReviewState';
import { versionPath } from '@/components/Versions';
import WaitsForYou from '@/components/WaitsForYou';
import Withdrawn from '@/components/Withdrawn';
import { type Dataset, newestReleased, type VersionFile, type Versions, type Viewer } from '@/lib/dataset-page';
import { formats, t } from '@/lib/i18n';

interface Props {
    dataset: Dataset;
    viewer: Viewer;
    versions: Versions;
    file: VersionFile;
}

/** What to know before reading on: how the page is open, and which version it shows. */
export default function Notices({ dataset, viewer, versions, file }: Props) {
    const version = versions.shown;
    const newest = newestReleased(versions);
    const isOlder = !!version && !!newest && version.number < newest.number;
    // An older one that was never released is not worth a notice: a newer one took its place.
    const first = versions.all[0];
    const waiting = first?.released_at || first?.withdrawn_at ? undefined : first;

    return (
        <>
            {viewer.opened_until && (
                <Callout
                    variant="warning"
                    heading={t('Open to you as an administrator until :time', {
                        time: new Date(viewer.opened_until).toLocaleTimeString(formats(), { timeStyle: 'short' }),
                    })}
                >
                    <Text>{t('Its owner knows your name and reason, and sees what you open and download.')}</Text>
                </Callout>
            )}
            {viewer.reviews && <WaitsForYou />}
            {isOlder && version && newest && (
                <Callout heading={t('This is version :number. There is a newer one.', { number: version.number })}>
                    <Text>
                        <Link href={`/datasets/${dataset.id}`}>
                            {t('Open version :number', { number: newest.number })}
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
            {version && versions.to_release && (
                <ReleaseVersion
                    version={version}
                    contents={versions.to_release}
                    isOlder={isOlder}
                    isOwner={viewer.is_owner}
                    reviewedBy={versions.reviewed_by}
                    review={versions.review}
                />
            )}
            {!versions.to_release && versions.review?.approved && versions.review.answer && (
                <ReviewState review={versions.review} isOwner={viewer.is_owner} />
            )}
            {version && file.withdrawn && (
                <Withdrawn
                    withdrawal={file.withdrawn}
                    number={version.number}
                    versionId={file.ready?.id}
                    canUndo={viewer.is_owner}
                />
            )}
        </>
    );
}
