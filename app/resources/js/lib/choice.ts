/** The one choice of a dashboard: a list of values, which narrows its charts and the shapes on its map. */

import type { MapLayer } from '@/lib/dataset-map';
import type { Draft } from '@/lib/map-draft';
import type { TableLayer } from '@/lib/chart-editor';

export const MOST_VALUES = 20;

export interface ChoiceColumn {
    version_id: string;
    /** Counted from 1, as in the question of a chart. */
    layer: number;
    column: string;
}

export interface Choice {
    id: string;
    title: string;
    values: string[];
    /** The version that the values were picked from. */
    version_id: string;
    columns: ChoiceColumn[];
}

/** The column that narrows the table of this layer, if one does. A question without a layer is about the only one. */
export function columnOf(choice: Choice, versionId: string, layer: number | null | undefined): string | undefined {
    return choice.columns.find((one) => one.version_id === versionId && one.layer === (layer ?? 1))?.column;
}

/** The shapes of the layers that hold the value. A layer of the file without a column for the choice stays whole. */
export function narrowed(layers: MapLayer[], choice: Choice | null | undefined, value: string | null): MapLayer[] {
    if (!choice || value === null) return layers;

    return layers.map((layer) => {
        const only = choice.columns.flatMap(({ version_id, layer: number, column }) => {
            const name = layer.version.version_id === version_id ? layer.version.layers?.[number - 1]?.name : undefined;

            return name === undefined ? [] : [{ sourceLayer: name, column, value }];
        });

        return only.length > 0 ? { ...layer, only } : layer;
    });
}

/** The value in the address, if the list holds it. */
export function chosenIn(search: string, choice: Choice | null | undefined): string | null {
    const value = new URLSearchParams(search).get('choice');

    return value !== null && choice?.values.includes(value) ? value : null;
}

/** A table that a chart or the map of a draft shows. */
export interface Used {
    version_id: string;
    layer: number;
    name: string;
    /** Those with text. */
    columns: string[];
}

/** The tables that the dashboard shows, each once, in the order of the tiles. */
export function usedIn(draft: Draft, tables: Record<string, TableLayer[]>): Used[] {
    const charts = (draft.tiles ?? []).flatMap(({ chart }) =>
        chart ? [{ version_id: chart.version_id, layer: chart.question.layer ?? 1 }] : [],
    );
    const onMap = draft.layers.flatMap(({ version_id }) =>
        (tables[version_id] ?? []).map(({ layer }) => ({ version_id, layer })),
    );
    const found = new Map<string, Used>();
    for (const { version_id, layer } of [...charts, ...onMap]) {
        const table = tables[version_id]?.find((one) => one.layer === layer);
        if (!table) continue;
        const columns = table.columns.flatMap(({ name, type }) => (type === 'text' ? [name] : []));
        found.set(JSON.stringify([version_id, layer]), { version_id, layer, name: table.name, columns });
    }

    return [...found.values()];
}

/** The draft without the columns of charts and layers that it does not have any more, which the server would refuse. */
export function pruned(draft: Draft): Draft {
    const { choice } = draft;
    if (!choice) return draft;
    const versions = new Set([
        ...draft.layers.map(({ version_id }) => version_id),
        ...(draft.tiles ?? []).flatMap(({ chart }) => (chart ? [chart.version_id] : [])),
    ]);
    const columns = choice.columns.filter(({ version_id }) => versions.has(version_id));

    return columns.length === choice.columns.length ? draft : { ...draft, choice: { ...choice, columns } };
}

/** A column of the same name in the other tables, as a start. */
export function columnsLike(used: Used[], column: string): ChoiceColumn[] {
    return used.flatMap(({ version_id, layer, columns }) =>
        columns.includes(column) ? [{ version_id, layer, column }] : [],
    );
}
