import Chart from '@/components/Chart';
import { kindOf, type ChartKind, type ChartPart } from '@/lib/chart';

/** The parts of a content that can hold a chart. */
export interface Parts {
    sections: { chart: ChartPart | null }[];
    tiles: { type: ChartKind | 'text' | 'map'; title: string | null; chart: ChartPart | null }[];
}

/** The numbers and charts of a story or a dashboard, one below the other. */
export default function PresentationCharts({ id, content }: { id: string; content: Parts }) {
    const charts = [
        ...content.sections.map(({ chart }) => chart && { chart, kind: kindOf(chart.question), title: null }),
        ...content.tiles.map(
            ({ type, title, chart }) => chart && type !== 'text' && type !== 'map' && { chart, kind: type, title },
        ),
    ].filter((part) => part !== null && part !== false);
    if (charts.length === 0) return null;

    return (
        <div className="flex flex-col gap-10">
            {charts.map(({ chart, kind, title }) => (
                <Chart key={chart.id} chart={chart} kind={kind} title={title} presentationId={id} />
            ))}
        </div>
    );
}
