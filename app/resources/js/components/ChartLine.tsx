import { CartesianGrid, Line, LineChart, Tooltip, XAxis, YAxis } from 'recharts';

import { axisNumber, placeText, type Line as Drawn, type Point } from '@/lib/chart';
import { timeTick, timeTicks } from '@/lib/chart-ticks';

/** With more points than this, a mark on each would hide the line. */
const MOST_MARKED = 40;
const LONGEST_TICK = 14;
/** The library writes its own colour on each text, which no class could change. */
const TICK = { fill: 'var(--chart-text)' };

/** The line of a chart. A file of its own, because the library that draws it is large. */
export default function ChartLine({ line, label }: { line: Drawn; label: string }) {
    const { points, scale } = line;
    const values = points.flatMap(({ value }) => value ?? []);
    const spread = Math.max(...values) - Math.min(...values);
    const first = points[0]?.x ?? 0;
    const last = points.at(-1)?.x ?? 0;
    const isMarked = points.length <= MOST_MARKED;

    const place = (x: number) => {
        if (scale === 'time') return timeTick(x, last - first);
        if (scale === 'number') return Math.abs(x) < 10_000 ? placeText(x) : axisNumber(x, last - first);
        const name = points[x]?.name ?? '';

        return name.length > LONGEST_TICK ? `${name.slice(0, LONGEST_TICK - 1)}…` : name;
    };

    return (
        <div className="h-64 w-full text-xs [--chart-text:var(--color-zinc-600)] dark:[--chart-text:var(--color-zinc-300)] text-[#257de0] dark:text-[#338ced] [&_.recharts-cartesian-grid_line]:stroke-zinc-200 dark:[&_.recharts-cartesian-grid_line]:stroke-zinc-700">
            <LineChart
                responsive
                data={points}
                aria-label={label}
                style={{ width: '100%', height: '100%' }}
                margin={{ top: 8, right: 16, bottom: 0, left: 0 }}
            >
                <CartesianGrid vertical={false} />
                <XAxis
                    dataKey="x"
                    type="number"
                    ticks={scale === 'time' ? timeTicks(first, last) : undefined}
                    domain={['dataMin', 'dataMax']}
                    // No mark between two years.
                    allowDecimals={points.some(({ x, name }) => name && !Number.isInteger(x))}
                    // Room for the names of the first and the last.
                    padding={scale === 'none' ? { left: 32, right: 32 } : undefined}
                    tick={TICK}
                    tickFormatter={place}
                    tickCount={5}
                    tickLine={false}
                    axisLine={false}
                    tickMargin={8}
                    minTickGap={12}
                />
                <YAxis
                    width="auto"
                    domain={['auto', 'auto']}
                    tick={TICK}
                    tickFormatter={(value: number) => axisNumber(value, spread)}
                    tickLine={false}
                    axisLine={false}
                />
                <Tooltip
                    isAnimationActive={false}
                    cursor={{ stroke: 'currentColor', strokeOpacity: 0.4 }}
                    content={({ active, payload }) => <Told point={active ? payload?.[0]?.payload : undefined} />}
                />
                <Line
                    dataKey="value"
                    type="linear"
                    stroke="currentColor"
                    strokeWidth={2}
                    isAnimationActive={false}
                    activeDot={{ r: 5, fill: 'currentColor' }}
                    dot={({ cx, cy, index, payload }) =>
                        (payload as Point).value !== null && (isMarked || (payload as Point).isAlone) ? (
                            <circle key={index} cx={cx} cy={cy} r={isMarked ? 4 : 3} fill="currentColor" />
                        ) : (
                            <g key={index} />
                        )
                    }
                />
            </LineChart>
        </div>
    );
}

/** What is at the pointer, or at the point that the arrow keys have reached. */
function Told({ point }: { point: Point | undefined }) {
    if (!point?.name) return null;

    return (
        <div className="max-w-56 rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm wrap-anywhere text-zinc-800 shadow-xs dark:border-zinc-600 dark:bg-zinc-700 dark:text-white">
            <div className="font-semibold tabular-nums">{point.text}</div>
            <div className="text-zinc-500 dark:text-zinc-300">{point.name}</div>
        </div>
    );
}
