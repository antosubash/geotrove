/** A tap on a raster shows the value of each band at that place. */

import type { LngLat, Map, Popup } from 'maplibre-gl';

import { t } from '@/lib/i18n';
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

/** `at` says which map of a NetCDF file is on the page. The answer closes the popup, and its question. */
export function showValues(
    map: Map,
    versionId: string,
    style: () => Style | null,
    at: () => MapAt | undefined = () => undefined,
): () => void {
    let popup: Popup | undefined;
    let asking: AbortController | undefined;
    const back = () => map.getCanvas().focus({ preventScroll: true });

    const ask = async (place: LngLat) => {
        popup?.remove();
        asking?.abort();
        const { signal } = (asking = new AbortController());
        const box = document.createElement('div');
        box.className = 'pr-6 text-sm text-zinc-900';
        // Read out when the answer arrives, as the popup is open before that.
        box.setAttribute('aria-live', 'polite');
        box.textContent = t('Reading the value…');
        const opened = openPopup(map, place, box);
        opened.on('close', back);
        popup = opened;

        const answer = await valuesAt(versionId, place.wrap(), at(), signal);
        if (signal.aborted) {
            return;
        }
        if (typeof answer === 'string') {
            box.textContent = answer;
        } else {
            const shown = described(answer, style());
            box.replaceChildren(popupContent(Object.keys(shown), shown));
        }
        // Chooses its side again: the answer is larger than the text before, and could reach out of the map.
        opened.setLngLat(place);
    };

    map.on('click', ({ lngLat, originalEvent }) => {
        if (originalEvent.detail > 1) {
            // The second half of a double click, which zooms.
            asking?.abort();
            popup?.remove();
        } else {
            void ask(lngLat);
        }
    });
    // A keyboard has no pointer, so it asks about the middle of the map.
    map.getCanvas().addEventListener('keydown', (event) => {
        if (event.key === 'Enter') {
            // Or the same key would also press the button that closes the popup, which gets the focus.
            event.preventDefault();
            void ask(map.getCenter());
        }
    });
    map.once('remove', () => asking?.abort());

    return () => {
        asking?.abort();
        // The focus stays where it is, such as on the time slider, unless it was in the popup that goes.
        if (!popup?.getElement()?.contains(document.activeElement)) popup?.off('close', back);
        popup?.remove();
    };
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
        const response = await fetch(`/versions/${versionId}/values/${lng}/${lat}${query}`, {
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
