/** What a tap on the map opens. */

import { type LngLatLike, type Map, Popup } from 'maplibre-gl';

export function openPopup(map: Map, place: LngLatLike, content: HTMLElement): Popup {
    // Popups are white in both themes, and so the button that closes one needs a dark colour.
    return new Popup({ maxWidth: 'min(280px, 80vw)', className: 'text-zinc-900' })
        .setLngLat(place)
        .setDOMContent(content)
        .addTo(map);
}

/** Names and values come from uploaded files, so they are only ever text. */
export function popupContent(columns: string[], properties: Record<string, unknown>): HTMLElement {
    const list = document.createElement('dl');
    list.className = 'max-h-48 overflow-y-auto pr-6 text-sm text-zinc-900 wrap-anywhere';
    for (const column of columns) {
        const name = document.createElement('dt');
        name.className = 'font-semibold';
        name.textContent = column;
        const value = document.createElement('dd');
        value.className = 'mb-1';
        value.textContent = Object.hasOwn(properties, column) ? String(properties[column]) : '–';
        list.append(name, value);
    }

    return list;
}
