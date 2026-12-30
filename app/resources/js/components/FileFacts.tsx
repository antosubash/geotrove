import { Button, Heading, Text } from '@/components/ui';
import { ArrowDownTrayIcon } from '@heroicons/react/16/solid';

import { columnType } from '@/lib/stored';
import type { ReadyFile } from '@/components/DatasetFile';
import { day } from '@/lib/day';
import { formats, msg, t } from '@/lib/i18n';
import type { RasterFacts, TableFacts, VectorFacts } from '@/lib/facts';

const SHAPES = { point: msg('Points'), line: msg('Lines'), polygon: msg('Areas'), mixed: msg('Mixed shapes') };

const number = (value: number) => value.toLocaleString(formats(), { maximumSignificantDigits: 6 });

/** What the file of the version on the page holds, as the converter found it. */
export default function FileFacts({ file }: { file: ReadyFile }) {
    const { facts } = file;
    const raster = facts && 'width' in facts ? facts : null;

    const rows: [string, string][] = [
        [t('Uploaded'), day(file.uploaded_at)],
        [t('File size'), file.size],
    ];
    if (raster) {
        const [across, down] = raster.pixel_size;
        rows.push(
            [t('Coordinate system'), raster.crs_name],
            [t('Size in pixels'), `${number(raster.width)} × ${number(raster.height)}`],
            [
                t('Pixel size'),
                t(':across × :down, in the units of the coordinate system', {
                    across: number(across),
                    down: number(down),
                }),
            ],
            [t('Bands'), number(raster.bands)],
        );
    }

    return (
        <div className="flex flex-col gap-3">
            <Heading level={2}>{t('About the file')}</Heading>
            <Rows rows={rows} />
            {raster?.variables && <Variables variables={raster.variables} count={raster.variable_count ?? 0} />}
            {facts && 'layers' in facts && <Layers facts={facts} file={file} />}
        </div>
    );
}

function Rows({ rows }: { rows: [string, string][] }) {
    return (
        <dl className="grid gap-x-6 text-sm sm:grid-cols-[max-content_1fr] sm:gap-y-1">
            {rows.map(([name, value]) => (
                <div key={name} className="contents">
                    <dt className="font-medium text-zinc-800 dark:text-white">{name}</dt>
                    <dd className="mb-2 min-w-0 wrap-anywhere text-zinc-500 sm:mb-0 dark:text-white/70">{value}</dd>
                </div>
            ))}
        </dl>
    );
}

/** The maps of a NetCDF file. */
function Variables({ variables, count }: { variables: NonNullable<RasterFacts['variables']>; count: number }) {
    return (
        <details className="text-sm text-zinc-500 dark:text-white/70">
            <summary className="cursor-pointer py-1 font-medium text-zinc-800 dark:text-white">
                {t('Variables (:count)', { count: number(count) })}
            </summary>
            <ul className="mt-2 flex flex-col gap-1">
                {variables.map(({ title, unit, times }, index) => (
                    <li key={index} className="wrap-anywhere">
                        {[title, unit].filter(Boolean).join(', ')}
                        {times[0] && ` · ${period(times)}`}
                    </li>
                ))}
            </ul>
            {count > variables.length && (
                <Text className="mt-2">{t('And :count more.', { count: number(count - variables.length) })}</Text>
            )}
        </details>
    );
}

/** As the file writes its times, which may be in a calendar that no date of a browser knows. */
function period(times: (string | null)[]): string {
    return times.length === 1
        ? String(times[0])
        : t(':count time steps from :first to :last', {
              count: number(times.length),
              first: String(times[0]),
              last: String(times[times.length - 1]),
          });
}

function Layers({ facts, file }: { facts: VectorFacts | TableFacts; file: ReadyFile }) {
    const more = facts.layer_count - facts.layers.length;

    return (
        <>
            {/* Long names are cut, so two may read the same. Their order does not change. */}
            {facts.layers.map((layer, position) => (
                <div key={position} className="flex flex-col gap-2">
                    {facts.layer_count > 1 && (
                        <Heading level={3} className="wrap-anywhere">
                            {layer.name}
                        </Heading>
                    )}
                    <Rows rows={'geometry' in layer ? shapeRows(layer) : [[t('Rows'), number(layer.rows)]]} />
                    {file.exports[position] && (
                        <OtherFormats
                            versionId={file.id}
                            layer={facts.layer_count > 1 ? position + 1 : null}
                            name={layer.name}
                            geojson={file.exports[position].geojson}
                            hasShapes={'geometry' in layer}
                        />
                    )}
                    {layer.column_count > 0 && (
                        <details className="text-sm text-zinc-500 dark:text-white/70">
                            <summary className="cursor-pointer py-1 font-medium text-zinc-800 dark:text-white">
                                {t('Columns (:count)', { count: number(layer.column_count) })}
                            </summary>
                            <ul className="mt-2 flex flex-col gap-1">
                                {layer.columns.map((column, index) => (
                                    <li key={index} className="wrap-anywhere">
                                        {column.name} · {columnType(column.type)}
                                    </li>
                                ))}
                            </ul>
                            {layer.column_count > layer.columns.length && (
                                <Text className="mt-2">
                                    {t('And :count more.', {
                                        count: number(layer.column_count - layer.columns.length),
                                    })}
                                </Text>
                            )}
                        </details>
                    )}
                </div>
            ))}
            {more > 0 && <Text>{t('And :count more layers.', { count: number(more) })}</Text>}
        </>
    );
}

function shapeRows(layer: VectorFacts['layers'][number]): [string, string][] {
    return [
        [t('Shapes'), t(SHAPES[layer.geometry])],
        [t('Rows'), number(layer.rows)],
        [t('Coordinate system'), layer.crs_name],
        ...(layer.coordinates ? [pointsFrom(layer.coordinates)] : []),
    ];
}

/** Which columns placed the points, so that a wrong choice can be seen. */
function pointsFrom([longitude, latitude]: [string, string]): [string, string] {
    return [t('Points from'), t(':longitude (longitude) and :latitude (latitude)', { longitude, latitude })];
}

interface FormatsProps {
    versionId: string;
    /** Nothing if the file has one layer. */
    layer: number | null;
    name: string;
    geojson: boolean;
    hasShapes: boolean;
}

/** The rows of a layer in formats that other programs open. Written when asked for, so they take a while to start. */
function OtherFormats({ versionId, layer, name, geojson, hasShapes }: FormatsProps) {
    const offered = geojson ? (['CSV', 'GeoJSON'] as const) : (['CSV'] as const);
    const query = layer === null ? '' : `?layer=${layer}`;

    return (
        <div className="flex flex-col items-start gap-2">
            <div className="flex flex-wrap gap-2">
                {offered.map((format) => (
                    // A plain link: the browser saves the file, which Inertia cannot.
                    <Button
                        key={format}
                        href={`/versions/${versionId}/download/${format.toLowerCase()}${query}`}
                        render={<a />}
                        aria-label={layer === null ? undefined : t('Download as :format: :name', { format, name })}
                        size="sm"
                        icon={ArrowDownTrayIcon}
                    >
                        {t('Download as :format', { format })}
                    </Button>
                ))}
            </div>
            {!geojson && hasShapes && (
                <Text>
                    {t(
                        'No GeoJSON here: it only holds longitude and latitude on WGS 84, and this layer is in another system. The CSV names the system.',
                    )}
                </Text>
            )}
        </div>
    );
}
