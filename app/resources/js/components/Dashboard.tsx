/** A dashboard as its readers see it: its tiles in their order, two beside each other where there is room. */

import { Card, Heading, Select, Text } from '@fluxui-dev/react';
import { useState } from 'react';

import Chart from '@/components/Chart';
import Markdown from '@/components/Markdown';
import ReadersMap from '@/components/ReadersMap';
import { chosenIn, columnOf, narrowed, type Choice } from '@/lib/choice';
import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import type { ContentTile } from '@/lib/map-draft';
import { besideOnPhone } from '@/lib/tiles';

type DashboardProps = {
    /** The page where people read it, such as `/presentations/…`. */
    readAt: string;
    /** Only those that this reader may see, so the next one takes the place of one that was left out. */
    tiles: ContentTile[];
    layers: MapLayer[];
    view: MapVersion['bounds'] | null;
    /** Only if this reader may see its list, and something is narrowed by it. */
    choice?: Choice | null | undefined;
};

export default function Dashboard({ readAt, tiles, layers, view, choice }: DashboardProps) {
    const [value, setValue] = useState(() => chosenIn(window.location.search, choice));
    const choose = (next: string | null) => {
        setValue(next);
        // The address holds it, so that the page can be sent on and loaded as it is.
        const url = new URL(window.location.href);
        if (next === null) url.searchParams.delete('choice');
        else url.searchParams.set('choice', next);
        window.history.replaceState(window.history.state, '', url);
    };
    const title = choice?.title || t('Choice');
    const beside = besideOnPhone(tiles);

    return (
        <>
            {choice && (
                <Select
                    label={title}
                    className="max-w-xs print:hidden"
                    // The place in the list, as a value can be any text, also an empty one.
                    value={value === null ? 'all' : String(choice.values.indexOf(value))}
                    onValueChange={(index) => choose(index === 'all' ? null : (choice.values[Number(index)] ?? null))}
                >
                    <Select.Option value="all">{t('All')}</Select.Option>
                    {choice.values.map((one, index) => (
                        <Select.Option key={one} value={String(index)}>
                            {one}
                        </Select.Option>
                    ))}
                </Select>
            )}
            {choice && value !== null && (
                <Text className="hidden wrap-anywhere print:block">
                    {title}: {value}
                </Text>
            )}
            <div className="grid grid-cols-2 gap-3 sm:gap-4">
                {tiles.map((tile) => (
                    <Card
                        key={tile.id}
                        size="sm"
                        className={`flex min-w-0 flex-col rounded-2xl print:break-inside-avoid ${
                            tile.type === 'map' ? 'overflow-hidden p-0' : 'gap-3 p-4 sm:p-5'
                        } ${beside.has(tile.id) ? '' : 'col-span-2'} ${tile.width === 'half' ? 'md:col-span-1' : ''}`}
                    >
                        {tile.title && !tile.chart && (
                            <Heading level={2} className={`wrap-anywhere ${tile.type === 'map' ? 'p-4 sm:px-5' : ''}`}>
                                {tile.title}
                            </Heading>
                        )}
                        {tile.chart && tile.type !== 'text' && tile.type !== 'map' && (
                            <>
                                <Chart
                                    chart={tile.chart}
                                    kind={tile.type}
                                    title={tile.title}
                                    level={2}
                                    readAt={readAt}
                                    choice={value}
                                />
                                {choice &&
                                    value !== null &&
                                    !columnOf(choice, tile.chart.version_id, tile.chart.question.layer) && (
                                        <Text size="sm" className="wrap-anywhere">
                                            {t('The choice of “:title” does not count for this chart.', { title })}
                                        </Text>
                                    )}
                            </>
                        )}
                        {tile.type === 'text' && tile.text && <Markdown text={tile.text} />}
                        {tile.type === 'map' && (
                            <ReadersMap layers={narrowed(layers, choice, value)} view={view} inTile />
                        )}
                    </Card>
                ))}
            </div>
        </>
    );
}
