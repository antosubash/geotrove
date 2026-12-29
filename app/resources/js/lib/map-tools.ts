/** The tools on the map of a dataset: full screen, the whole dataset again, a scale and coordinates. */

import { formats, msg, t } from '@/lib/i18n';
import {
    FullscreenControl,
    ScaleControl,
    type FitBoundsOptions,
    type IControl,
    type LngLat,
    type LngLatBoundsLike,
    type Map,
} from 'maplibre-gl';

import './map-tools.css';

/** `bounds` and `fit` are read when the button is pressed. `label` names it where the map shows more than one. */
export function addMapTools(
    map: Map,
    bounds: LngLatBoundsLike,
    fit: FitBoundsOptions,
    label: string = msg('Show the whole dataset'),
): void {
    // Where a browser cannot do full screen, as on an iPhone, the control fills the window instead. It is told
    // so: left to find out by itself, it cannot always leave again.
    map.addControl(new FullscreenControl({ pseudo: !document.fullscreenEnabled }), 'top-right');
    map.addControl(wholeMap(bounds, fit, label), 'top-right');
    // Both in one corner, the coordinates above the scale: side by side they do not fit on a phone.
    map.addControl(new ScaleControl(), 'bottom-left');
    map.addControl(coordinates(), 'bottom-left');
}

/** Latitude first, as it is usually said. Four decimals are about ten metres. */
export function coordinatesText({ lng, lat }: { lng: number; lat: number }): string {
    const number = (value: number) =>
        formats()
            ? value.toLocaleString(formats(), { minimumFractionDigits: 4, maximumFractionDigits: 4 })
            : value.toFixed(4);
    const part = (value: number, positive: string, negative: string) =>
        `${number(Math.abs(value))}° ${t(value < 0 ? negative : positive)}`;

    return `${part(lat, msg('N'), msg('S'))}, ${part(lng, msg('E'), msg('W'))}`;
}

function wholeMap(bounds: LngLatBoundsLike, fit: FitBoundsOptions, label: string): IControl {
    const group = document.createElement('div');

    return {
        onAdd(map) {
            group.className = 'maplibregl-ctrl maplibregl-ctrl-group';
            const button = document.createElement('button');
            button.type = 'button';
            button.title = t(label);
            button.setAttribute('aria-label', button.title);
            button.className = 'map-whole';
            button.addEventListener('click', () => map.fitBounds(bounds, fit));
            group.append(button);

            return group;
        },
        onRemove: () => group.remove(),
    };
}

/**
 * The place under the mouse, or the one last tapped or clicked. A keyboard has no pointer, so after a move
 * with it this is the middle of the map, which is then marked.
 */
function coordinates(): IControl {
    const box = document.createElement('div');
    const middle = document.createElement('div');
    // Read out, and never hidden: a region that appears with its text is often passed over. The box that is
    // seen says nothing by itself, as a mouse that moves would be read out all the time.
    const said = document.createElement('div');
    let tapped: LngLat | undefined;

    const centreText = (place: LngLat) => t('Centre: :place', { place: coordinatesText(place.wrap()) });

    const show = (place: LngLat | undefined, { announce = false, centre = false } = {}) => {
        middle.hidden = !centre;
        box.hidden = !place;
        if (place) {
            box.textContent = centre ? centreText(place) : coordinatesText(place.wrap());
            if (announce) said.textContent = box.textContent;
        }
    };

    return {
        getDefaultPosition: () => 'bottom-left',
        onAdd(map) {
            box.className = 'maplibregl-ctrl map-coordinates';
            middle.className = 'map-middle';
            middle.setAttribute('aria-hidden', 'true');
            said.className = 'sr-only';
            // Not `role="status"`: the pages have their own, and the map's would be a second one.
            said.setAttribute('aria-live', 'polite');
            show(undefined);
            map.getContainer().append(middle);
            map.getContainer().append(said);
            map.on('mousemove', ({ lngLat }) => show(lngLat));
            map.on('mouseout', () => show(tapped));
            map.on('click', ({ lngLat }) => {
                tapped = lngLat;
                show(tapped, { announce: true });
            });
            map.on('moveend', (event: { originalEvent?: Event }) => {
                if (event.originalEvent?.type === 'keydown') {
                    show(map.getCenter(), { announce: true, centre: true });
                } else if (!middle.hidden && box.textContent !== centreText(map.getCenter())) {
                    // The map has moved on, and the middle that was named is not the middle any more.
                    said.textContent = '';
                    show(tapped);
                }
            });

            return box;
        },
        onRemove() {
            box.remove();
            middle.remove();
            said.remove();
        },
    };
}
