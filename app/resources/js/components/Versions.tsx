import { Badge, Heading, Link, Text } from '@fluxui-dev/react';

import CopyButton from '@/components/CopyButton';
import { day } from '@/lib/day';
import { rich, t } from '@/lib/i18n';
import type { ShownVersion, Version } from '@/lib/version';

/** Where a version is shown. Its number never changes, so neither does this. */
export const versionPath = (datasetId: string, version: Version) => `/datasets/${datasetId}/versions/${version.number}`;

/** What is known about the version on the page. */
export function AboutVersion({ version, citation }: { version: ShownVersion; citation: string | null }) {
    return (
        <section className="flex flex-col gap-2">
            <Heading level={2}>{t('Version :number', { number: version.number })}</Heading>
            <Text>
                {version.released_at
                    ? t('Released on :date', { date: day(version.released_at) })
                    : t('Not released yet')}
            </Text>
            {version.change_note && <Text className="whitespace-pre-line wrap-anywhere">{version.change_note}</Text>}
            {citation && (
                <>
                    <Heading level={3} className="mt-2">
                        {t('How to cite')}
                    </Heading>
                    <Text className="wrap-anywhere select-all">{citation}</Text>
                    <div className="flex flex-wrap items-center gap-3">
                        <CopyButton
                            value={() => citation}
                            label={t('Copy citation')}
                            done={t('Citation copied')}
                            refused={t('Your browser did not copy it. Copy the citation from here.')}
                        />
                    </div>
                </>
            )}
            {version.checksum && (
                <Text size="sm" className="wrap-anywhere">
                    {rich('SHA-256 of the file: :checksum', { checksum: <code>{version.checksum}</code> })}
                </Text>
            )}
        </section>
    );
}

interface Props {
    datasetId: string;
    versions: Version[];
    /** The number of the version on the page. */
    current?: number;
}

/** All versions that the visitor may see, newest first. */
export default function Versions({ datasetId, versions, current }: Props) {
    return (
        <section>
            <Heading level={2}>{t('All versions')}</Heading>
            <ul className="mt-2 flex flex-col divide-y divide-zinc-200 dark:divide-white/10">
                {versions.map((version) => (
                    <li key={version.number} className="flex flex-col gap-1 py-3">
                        <div className="flex flex-wrap items-center gap-2 text-sm">
                            <Link
                                href={versionPath(datasetId, version)}
                                aria-current={version.number === current ? 'page' : undefined}
                            >
                                {t('Version :number', { number: version.number })}
                            </Link>
                            {version.number === current && <Badge size="sm">{t('On this page')}</Badge>}
                            {version.withdrawn_at && (
                                <Badge size="sm" color="amber">
                                    {t('Withdrawn')}
                                </Badge>
                            )}
                            {!version.released_at && (
                                <Badge size="sm" color="sky">
                                    {t('Not released')}
                                </Badge>
                            )}
                        </div>
                        <Text size="sm" className="wrap-anywhere">
                            {[version.released_at && day(version.released_at), version.name, version.size]
                                .filter(Boolean)
                                .join(' · ')}
                        </Text>
                        {version.change_note && version.number !== current && (
                            <Text size="sm" className="line-clamp-3 whitespace-pre-line wrap-anywhere">
                                {version.change_note}
                            </Text>
                        )}
                    </li>
                ))}
            </ul>
        </section>
    );
}
