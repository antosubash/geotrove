import { Button, Heading, Text } from '@fluxui-dev/react';
import { ArrowDownTrayIcon } from '@fluxui-dev/react/icons';

import type { ReadyFile } from '@/components/DatasetFile';
import { day } from '@/lib/day';
import type { VectorFacts } from '@/lib/facts';

const SHAPES = { point: 'Points', line: 'Lines', polygon: 'Areas', mixed: 'Mixed shapes' };

const number = (value: number) => value.toLocaleString(undefined, { maximumSignificantDigits: 6 });

/** What the file of the version on the page holds, as the converter found it. */
export default function FileFacts({ file }: { file: ReadyFile }) {
    const { facts } = file;
    const raster = facts && 'width' in facts ? facts : null;

    const rows: [string, string][] = [
        ['Uploaded', day(file.uploaded_at)],
        ['File size', file.size],
    ];
    if (raster) {
        const [across, down] = raster.pixel_size;
        rows.push(
            ['Coordinate system', raster.crs_name],
            ['Size in pixels', `${number(raster.width)} × ${number(raster.height)}`],
            ['Pixel size', `${number(across)} × ${number(down)}, in the units of the coordinate system`],
            ['Bands', number(raster.bands)],
        );
    }

    return (
        <div className="flex flex-col gap-3">
            <Heading level={2}>About the file</Heading>
            <Rows rows={rows} />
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

function Layers({ facts, file }: { facts: VectorFacts; file: ReadyFile }) {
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
                    <Rows
                        rows={[
                            ['Shapes', SHAPES[layer.geometry]],
                            ['Rows', number(layer.rows)],
                            ['Coordinate system', layer.crs_name],
                        ]}
                    />
                    {file.exports[position] && (
                        <OtherFormats
                            versionId={file.id}
                            layer={facts.layer_count > 1 ? position + 1 : null}
                            name={layer.name}
                            geojson={file.exports[position].geojson}
                        />
                    )}
                    {layer.column_count > 0 && (
                        <details className="text-sm text-zinc-500 dark:text-white/70">
                            <summary className="cursor-pointer py-1 font-medium text-zinc-800 dark:text-white">
                                Columns ({number(layer.column_count)})
                            </summary>
                            <ul className="mt-2 flex flex-col gap-1">
                                {layer.columns.map((column, index) => (
                                    <li key={index} className="wrap-anywhere">
                                        {column.name} · {column.type}
                                    </li>
                                ))}
                            </ul>
                            {layer.column_count > layer.columns.length && (
                                <Text className="mt-2">
                                    And {number(layer.column_count - layer.columns.length)} more.
                                </Text>
                            )}
                        </details>
                    )}
                </div>
            ))}
            {more > 0 && <Text>And {number(more)} more layers.</Text>}
        </>
    );
}

interface FormatsProps {
    versionId: string;
    /** Nothing if the file has one layer. */
    layer: number | null;
    name: string;
    geojson: boolean;
}

/** The rows of a layer in formats that other programs open. Written when asked for, so they take a while to start. */
function OtherFormats({ versionId, layer, name, geojson }: FormatsProps) {
    const formats = geojson ? (['CSV', 'GeoJSON'] as const) : (['CSV'] as const);
    const query = layer === null ? '' : `?layer=${layer}`;

    return (
        <div className="flex flex-col items-start gap-2">
            <div className="flex flex-wrap gap-2">
                {formats.map((format) => (
                    // A plain link: the browser saves the file, which Inertia cannot.
                    <Button
                        key={format}
                        href={`/versions/${versionId}/download/${format.toLowerCase()}${query}`}
                        render={<a />}
                        aria-label={layer === null ? undefined : `Download as ${format}: ${name}`}
                        size="sm"
                        icon={ArrowDownTrayIcon}
                    >
                        Download as {format}
                    </Button>
                ))}
            </div>
            {!geojson && (
                <Text>
                    No GeoJSON here: it only holds longitude and latitude on WGS 84, and this layer is in another
                    system. The CSV names the system.
                </Text>
            )}
        </div>
    );
}
