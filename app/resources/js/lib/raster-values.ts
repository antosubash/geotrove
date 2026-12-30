/** A tap on a raster shows the value of each band at that place. */

import type { LngLat, Map, Popup } from 'maplibre-gl';

import { t } from '@/lib/i18n';
import { readerRequest } from '@/lib/reader-requests';
import { NEEDS_TWO_STEP } from '@/lib/needs-two-step';
import { openPopup, popupContent } from '@/lib/popup';
import type { MapAt } from '@/lib/dataset-map';
import type { Style } from '@/lib/style';

export interface Values {
    /** False for a place outside the raster. */
    inside: boolean;
    /** `null` where a band has no data. Infinity is a text. */
    values: (number | string | null)[];
    /** All bands of the file, also those that its copy for the map leaves out. */
    bands: number;
    /** These four say which map of a NetCDF file was read, and are missing for a file with one map. */
    title?: string;
    level?: string | null;
    unit?: string | null;
    time?: string | null;
}

/** The copy for the map has all bands of a file with up to this many. */
const KEPT_BANDS = 4;

/** One thing that a tap can tell of: the shape of a vector file that it found, or a raster to ask. */
export type Target = { title?: string } & (
    | { content: HTMLElement }
    | {
          versionId: string;
          style: Style | null;
          at?: MapAt;
          /** Outside these the raster is not asked. */
          bounds?: [number, number, number, number];
      }
);

/** A tap on a raster alone. `at` says which map of a NetCDF file is on the page. */
export function showValues(
    map: Map,
    versionId: string,
    style: () => Style | null,
    at: () => MapAt | undefined = () => undefined,
): () => void {
    return showTaps(map, () => [{ versionId, style: style(), at: at() }]);
}

/**
 * A tap shows what the highest of `targets` has at that place: a shape, or the values of a raster that has one
 * there. The answer closes the popup, and its question.
 */
export function showTaps(map: Map, targets: (place: LngLat) => Target[]): () => void {
    let popup: Popup | undefined;
    let asking: AbortController | undefined;
    const back = () => map.getCanvas().focus({ preventScroll: true });
    const close = () => {
        asking?.abort();
        // The focus stays where it is, such as on the time slider, unless it was in the popup that goes.
        if (!popup?.getElement()?.contains(document.activeElement)) popup?.off('close', back);
        popup?.remove();
    };

    const ask = async (place: LngLat, found: Target[]) => {
        popup?.remove();
        asking?.abort();
        const top = found[0];
        if (!top) return;
        if ('content' in top) {
            popup = openPopup(map, place, titled(top.title, top.content));

            return;
        }
        const { signal } = (asking = new AbortController());
        const box = document.createElement('div');
        box.className = 'pr-6 text-sm text-zinc-900';
        // Read out when the answer arrives, as the popup is open before that.
        box.setAttribute('aria-live', 'polite');
        box.textContent = t('Reading the value…');
        const opened = openPopup(map, place, box);
        opened.on('close', back);
        popup = opened;

        const shown = await answerFrom(found, place.wrap(), signal);
        if (signal.aborted) {
            return;
        }
        if (shown === undefined) {
            opened.remove();

            return;
        }
        if (typeof shown === 'string') {
            box.textContent = shown;
        } else {
            box.replaceChildren(...shown);
        }
        // Chooses its side again: the answer is larger than the text before, and could reach out of the map.
        opened.setLngLat(place);
    };

    map.on('click', ({ lngLat, originalEvent }) => {
        const found = targets(lngLat);
        if (originalEvent.detail > 1 && found.some((target) => 'versionId' in target)) {
            // The second half of a double click, which zooms.
            asking?.abort();
            popup?.remove();
        } else {
            void ask(lngLat, found);
        }
    });
    // A keyboard has no pointer, so it asks about the middle of the map.
    map.getCanvas().addEventListener('keydown', (event) => {
        if (event.key === 'Enter') {
            // Or the same key would also press the button that closes the popup, which gets the focus.
            event.preventDefault();
            const place = map.getCenter();
            void ask(place, targets(place));
        }
    });
    map.once('remove', () => asking?.abort());

    return close;
}

/**
 * What the popup shows: the highest target that has something, or else what the highest raster says of having
 * nothing. A text says why nothing can be told, and `undefined` that there is nothing to tell.
 */
async function answerFrom(
    found: Target[],
    place: { lng: number; lat: number },
    signal: AbortSignal,
): Promise<Node[] | string | undefined> {
    let empty: Node[] | undefined;
    for (const target of found) {
        if ('content' in target) {
            return [titled(target.title, target.content)];
        }
        if (target.bounds && !within(place, target.bounds)) continue;
        const answer = await valuesAt(target.versionId, place, target.at, signal);
        if (signal.aborted) return undefined;
        if (typeof answer === 'string') return target.title ? `${target.title}: ${answer}` : answer;
        const shown = described(answer, target.style);
        const list = popupContent(Object.keys(shown), shown);
        const nodes = [titled(target.title, list)];
        if (answer.inside && answer.values.some((value) => value !== null)) {
            return nodes;
        }
        empty ??= nodes;
    }

    return empty;
}

function within({ lng, lat }: { lng: number; lat: number }, [west, south, east, north]: number[]): boolean {
    return lng >= west! && lng <= east! && lat >= south! && lat <= north!;
}

/** The content with the name of its layer above it, where the map has several. */
function titled(title: string | undefined, content: HTMLElement): HTMLElement {
    if (!title) return content;
    const box = document.createElement('div');
    const heading = document.createElement('p');
    heading.className = 'pr-6 text-sm font-semibold text-zinc-900 wrap-anywhere';
    // A title comes from a person, so it is only ever text.
    heading.textContent = title;
    box.append(heading, content);

    return box;
}

/** What the server says, or why it says nothing. */
async function valuesAt(
    versionId: string,
    { lng, lat }: { lng: number; lat: number },
    at: MapAt | undefined,
    signal: AbortSignal,
): Promise<Values | string> {
    try {
        const query = at ? `?variable=${at.variable}&step=${at.step}` : '';
        const response = await readerRequest(`/versions/${versionId}/values/${lng}/${lat}${query}`, {
            headers: { Accept: 'application/json' },
            signal,
        });
        if (response.status === 429) {
            return t('Too many questions in a short time. Try again in a minute.');
        }
        if (response.status === 403) {
            return `${t(NEEDS_TWO_STEP)}. ${t('Open this page again to set it up.')}`;
        }
        if (response.ok) {
            return (await response.json()) as Values;
        }
    } catch {
        // The same as an answer that says nothing.
    }

    return t('The value cannot be read now. Try again, or open this page again.');
}

/** Names and texts for the popup. */
export function described(answer: Values, style: Style | null): Record<string, string> {
    const { title, time } = answer;
    if (title === undefined) {
        return bandsOf(answer, style);
    }

    return {
        [t('Variable')]: title,
        ...(time ? { [t('Time step')]: time } : {}),
        ...bandsOf(answer, style),
    };
}

function bandsOf({ inside, values, bands, unit }: Values, style: Style | null): Record<string, string> {
    if (!inside) {
        return { [t('Value')]: t('Outside the raster') };
    }
    if (values.every((value) => value === null)) {
        return { [t('Value')]: t('No data') };
    }
    const text = (value: Values['values'][number]) => {
        const label = style?.type === 'classes' && style.classes.find((entry) => entry.value === value)?.label;

        const read = unit ? `${value} ${unit}` : String(value);

        return value === null ? t('No data') : label ? `${read} (${label})` : read;
    };
    if (bands === 1) {
        return { [t('Value')]: text(values[0]) };
    }
    const shown = Object.fromEntries(
        values.map((value, index) => [t('Band :number', { number: index + 1 }), text(value)]),
    );

    return bands > KEPT_BANDS
        ? { ...shown, [t('Other bands')]: t(':count, not on the map', { count: bands - values.length }) }
        : shown;
}
