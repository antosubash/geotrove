import { Link, Text } from '@fluxui-dev/react';

import CopyField from '@/components/CopyField';
import Fold, { FoldHeading } from '@/components/Fold';
import type { Programs } from '@/lib/dataset-page';
import { t } from '@/lib/i18n';

/** The address that QGIS and other programs take, and the steps there. */
export default function OtherPrograms({ programs }: { programs: Programs | null }) {
    if (!programs) return null;
    const { kind, address, zoom, needs_token: needsToken } = programs;

    const layer = {
        raster: 'Add WMS/WMTS Layer',
        features: 'Add WFS / OGC API - Features Layer',
        tiles: 'Add Vector Tile Layer',
    }[kind];

    return (
        <Fold label={t('Use in QGIS and other programs')}>
            <div className="flex flex-col gap-3">
                <FoldHeading>{t('Use in QGIS and other programs')}</FoldHeading>
                <Text>
                    {kind === 'tiles'
                        ? t('This address names one version. After a new release, take the new address from here.')
                        : t('This address gives the newest released version.')}
                </Text>
                <CopyField label={t('Address')} value={address} />
                <ol className="flex list-decimal flex-col gap-2 pl-5 text-sm text-zinc-500 dark:text-white/70">
                    {needsToken && (
                        <li>
                            {t('This dataset is not public, so QGIS needs a token.')}{' '}
                            <Link href="/tokens">{t('Create an access token')}</Link>
                        </li>
                    )}
                    <li>{t('In QGIS, choose Layer, Add Layer, :layer.', { layer })}</li>
                    <li>{t('Make a new connection and paste the address.')}</li>
                    {zoom && <li>{t('Set the zoom levels from :min to :max.', { min: zoom[0], max: zoom[1] })}</li>}
                    {needsToken && (
                        <li className="wrap-anywhere">
                            {t(
                                'Under Authentication, add a configuration of the type API Header, with the key Authorization and as value Bearer, a space and your token.',
                            )}
                        </li>
                    )}
                    <li>{t('Add the layer to the map.')}</li>
                </ol>
            </div>
        </Fold>
    );
}
