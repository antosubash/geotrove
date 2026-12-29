/** The maps of a NetCDF file: which one is shown, how it looks, and how the page changes between them. */

import type { MapAt, MapVersion, Variable } from '@/lib/dataset-map';
import type { payloadFrom, Style } from '@/lib/style';

/** The place that the address of the page names. What names no map is the first one. */
export function atFromSearch(search: string, series: Variable[]): MapAt {
    const asked = new URLSearchParams(search);
    const place = (name: string, count: number) => {
        const number = Number(asked.get(name) ?? 0);

        return Number.isInteger(number) && number >= 0 && number < count ? number : 0;
    };
    const variable = place('variable', series.length);

    return { variable, step: place('step', series[variable]!.times.length) };
}

/** The address with this place in it. The first map needs none. */
export function searchWith(address: string, at: MapAt): string {
    const url = new URL(address, 'http://page.invalid');
    url.searchParams.delete('variable');
    url.searchParams.delete('step');
    if (at.variable !== 0 || at.step !== 0) {
        url.searchParams.set('variable', String(at.variable));
        url.searchParams.set('step', String(at.step));
    }

    return url.pathname + url.search + url.hash;
}

/** The saved style of one variable, if it has one. */
export function styleOf(style: Style | null, variable: Variable): Style | null {
    if (style?.type !== 'series') {
        return null;
    }

    return (
        style.variables.find((entry) => entry.variable === variable.name && entry.level === variable.level)?.style ??
        null
    );
}

/** The version as far as one of its maps goes, which the rest of the page draws like a file with one map. */
export function mapAt(version: MapVersion, at: MapAt): MapVersion {
    const variable = version.series?.[at.variable];

    return variable ? { ...version, at, range: variable.range, style: styleOf(version.style, variable) } : version;
}

/** The whole style to save: what was changed now, and what was saved before for the other variables. */
export function seriesPayload(version: MapVersion, changed: ReadonlyMap<number, ReturnType<typeof payloadFrom>>) {
    return {
        type: 'series',
        variables: (version.series ?? []).flatMap((variable, index) => {
            const style = changed.get(index) ?? styleOf(version.style, variable);

            return style ? [{ variable: variable.name, level: variable.level, style }] : [];
        }),
    };
}

/** What the server found wrong, each with the variable that it was found in. A form's own rules do not name it. */
export function namedErrors(
    found: Record<string, string>,
    sent: { variable: string; level: string | null }[],
    series: Variable[],
): string[] {
    const named = Object.entries(found).map(([key, problem]) => {
        const place = /^variables\.(\d+)\./.exec(key);
        const entry = place && sent[Number(place[1])];
        const variable = entry && series.find((one) => one.name === entry.variable && one.level === entry.level);

        // Called as in the list of the page.
        return variable ? `${variable.title}: ${problem}` : problem;
    });

    return [...new Set(named)];
}

/** The step of another variable that stands for the same time as the one shown, and else its first. */
export function stepFor(series: Variable[], at: MapAt, variable: number): number {
    return Math.max(0, series[variable]!.times.indexOf(series[at.variable]!.times[at.step] ?? ''));
}

/** What a time step is called. Nothing for a variable without time. */
export function timeOf({ times }: Variable, step: number): string | null {
    return times[step] ?? (times.length > 1 ? `${step + 1} / ${times.length}` : null);
}

/**
 * The style that a layer of a map gets when its author changes the colours of the map that is shown. A NetCDF file has
 * colours for each variable: the others stay as the layer had them, and else as the dataset has them.
 */
export function restyled(version: MapVersion, own: Style | null, variable: number, style: Style): Style {
    const chosen = version.series?.[variable];
    if (!chosen) return style;
    const before = own ?? version.style;
    const entries = before?.type === 'series' ? before.variables : [];
    const others = entries.filter((one) => one.variable !== chosen.name || one.level !== chosen.level);

    return { type: 'series', variables: [...others, { variable: chosen.name, level: chosen.level, style }] };
}
