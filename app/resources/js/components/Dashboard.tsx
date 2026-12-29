/** A dashboard as its readers see it: its tiles in their order, two beside each other where there is room. */

import { Card, Heading } from '@fluxui-dev/react';

import Chart from '@/components/Chart';
import Markdown from '@/components/Markdown';
import ReadersMap from '@/components/ReadersMap';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import type { ContentTile } from '@/lib/map-draft';

type DashboardProps = {
    /** The page where people read it, such as `/presentations/…`. */
    readAt: string;
    /** Only those that this reader may see, so the next one takes the place of one that was left out. */
    tiles: ContentTile[];
    layers: MapLayer[];
    view: MapVersion['bounds'] | null;
};

export default function Dashboard({ readAt, tiles, layers, view }: DashboardProps) {
    return (
        <div className="grid grid-cols-1 items-start gap-4 md:grid-cols-2">
            {tiles.map((tile) => (
                <Card
                    key={tile.id}
                    size="sm"
                    className={`flex min-w-0 flex-col gap-3 print:break-inside-avoid ${tile.width === 'full' ? 'md:col-span-2' : ''}`}
                >
                    {tile.title && !tile.chart && (
                        <Heading level={2} className="wrap-anywhere">
                            {tile.title}
                        </Heading>
                    )}
                    {tile.chart && tile.type !== 'text' && tile.type !== 'map' && (
                        <Chart chart={tile.chart} kind={tile.type} title={tile.title} level={2} readAt={readAt} />
                    )}
                    {tile.type === 'text' && tile.text && <Markdown text={tile.text} />}
                    {tile.type === 'map' && <ReadersMap layers={layers} view={view} />}
                </Card>
            ))}
        </div>
    );
}
