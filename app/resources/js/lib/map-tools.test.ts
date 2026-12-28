import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { addMapTools, coordinatesText } from './map-tools';

vi.mock('maplibre-gl', () => ({
    FullscreenControl: class {
        constructor(readonly options: { pseudo: boolean }) {}
    },
    ScaleControl: class {},
}));

type Element = {
    children: Element[];
    className: string;
    textContent: string;
    title: string;
    type: string;
    hidden: boolean;
    attributes: Record<string, string>;
    append: (child: Element) => void;
    setAttribute: (name: string, value: string) => void;
    addEventListener: (event: string, listener: () => void) => void;
    click: () => void;
    remove: () => void;
};

function element(): Element {
    const listeners = new Map<string, () => void>();
    const made: Element = {
        children: [],
        className: '',
        textContent: '',
        title: '',
        type: '',
        hidden: false,
        attributes: {},
        append: (child) => made.children.push(child),
        setAttribute: (name, value) => (made.attributes[name] = value),
        addEventListener: (event, listener) => listeners.set(event, listener),
        click: () => listeners.get('click')?.(),
        remove: () => {},
    };

    return made;
}

type Control = { onAdd?: (map: unknown) => Element };

function fakeMap() {
    const listeners = new Map<string, (event?: unknown) => void>();
    const container = element();
    const controls: { control: Control; position: string | undefined }[] = [];
    const map = {
        fitBounds: vi.fn(),
        getContainer: () => container,
        getCenter: () => at(16.5, 48.25),
        addControl: (control: Control, position?: string) => controls.push({ control, position }),
        on: (event: string, listener: (event?: unknown) => void) => listeners.set(event, listener),
    };
    const fire = (event: string, detail?: unknown) => listeners.get(event)?.(detail);

    return { map, container, controls, fire };
}

function at(lng: number, lat: number) {
    return { wrap: () => ({ lng: ((((lng + 180) % 360) + 360) % 360) - 180, lat }) };
}

function open() {
    const fake = fakeMap();
    addMapTools(
        fake.map as never,
        [
            [15, 48],
            [16, 49],
        ],
        { padding: 24, maxZoom: 11 },
    );
    const [, whole, , coordinates] = fake.controls.map(({ control }) => control);
    const button = whole!.onAdd!(fake.map).children[0]!;
    const readout = coordinates!.onAdd!(fake.map);
    const [middle, said] = fake.container.children;

    return { ...fake, button, readout, middle: middle!, said: said! };
}

beforeEach(() => vi.stubGlobal('document', { createElement: element, fullscreenEnabled: true }));
afterEach(() => vi.unstubAllGlobals());

describe('coordinatesText', () => {
    it('names the latitude first, with its half of the world', () => {
        expect(coordinatesText({ lng: 16.37381, lat: 48.20817 })).toBe('48.2082° N, 16.3738° E');
        expect(coordinatesText({ lng: -70.6693, lat: -33.4489 })).toBe('33.4489° S, 70.6693° W');
    });
});

describe('addMapTools', () => {
    it('adds full screen, the whole dataset, a scale and the coordinates', () => {
        const { controls } = open();

        expect(controls.map(({ position }) => position)).toEqual([
            'top-right',
            'top-right',
            'bottom-left',
            'bottom-left',
        ]);
    });

    // MapLibre falls back on its own, but then cannot leave again where `exitFullscreen` exists.
    it('fills the window itself where the browser has no full screen, as on an iPhone', () => {
        expect(open().controls[0]!.control).toHaveProperty('options.pseudo', false);

        vi.stubGlobal('document', { createElement: element });

        expect(open().controls[0]!.control).toHaveProperty('options.pseudo', true);
    });

    it('goes back to the whole dataset with a button that has a name', () => {
        const { button, map } = open();

        button.click();

        expect(button.attributes['aria-label']).toBe('Show the whole dataset');
        expect(button.type).toBe('button');
        expect(map.fitBounds).toHaveBeenCalledWith(
            [
                [15, 48],
                [16, 49],
            ],
            { padding: 24, maxZoom: 11 },
        );
    });

    it('says nothing about a place until one is pointed at', () => {
        const { readout, middle } = open();

        expect(readout.hidden).toBe(true);
        expect(middle.hidden).toBe(true);
    });

    it('follows the mouse, and goes back to the tapped place when it leaves', () => {
        const { readout, fire } = open();

        fire('mousemove', { lngLat: at(1, 2) });
        expect(readout.textContent).toBe('2.0000° N, 1.0000° E');
        fire('mouseout');
        expect(readout.hidden).toBe(true);

        fire('click', { lngLat: at(3, 4) });
        fire('mousemove', { lngLat: at(5, 6) });
        fire('mouseout');

        expect(readout.textContent).toBe('4.0000° N, 3.0000° E');
        expect(readout.hidden).toBe(false);
    });

    it('reads a place on a repeated world as the same place', () => {
        const { readout, fire } = open();

        fire('click', { lngLat: at(376, 4) });

        expect(readout.textContent).toBe('4.0000° N, 16.0000° E');
    });

    // A region that appears with its text is often not read out, so it is there from the start.
    it('announces a tap but not every movement of the mouse', () => {
        const { said, fire } = open();
        expect(said.attributes['aria-live']).toBe('polite');
        // The style page has a status of its own, which a second one would make unclear.
        expect(said.attributes).not.toHaveProperty('role');
        expect(said.hidden).toBe(false);

        fire('mousemove', { lngLat: at(1, 2) });
        expect(said.textContent).toBe('');
        fire('click', { lngLat: at(3, 4) });
        expect(said.textContent).toBe('4.0000° N, 3.0000° E');
    });

    it('gives the middle of the map, and marks it, after a move with the keyboard', () => {
        const { readout, middle, fire } = open();

        fire('moveend', { originalEvent: { type: 'keydown' } });

        expect(readout.textContent).toBe('Centre: 48.2500° N, 16.5000° E');
        expect(middle.hidden).toBe(false);

        fire('mousemove', { lngLat: at(1, 2) });
        expect(middle.hidden).toBe(true);
    });

    it('takes the middle away when the map moves in any other way', () => {
        const { map, readout, middle, said, fire } = open();
        fire('click', { lngLat: at(3, 4) });
        fire('moveend', { originalEvent: { type: 'keydown' } });

        // A change of size keeps the middle where it was, as on the way into full screen.
        fire('moveend', {});
        expect(middle.hidden).toBe(false);

        // A drag, a button or the whole dataset again.
        map.getCenter = () => at(1, 2);
        fire('moveend', {});

        expect(middle.hidden).toBe(true);
        expect(readout.textContent).toBe('4.0000° N, 3.0000° E');
        expect(said.textContent).toBe('');
    });

    it('does not do so after any other move', () => {
        const { readout, fire } = open();

        fire('moveend', { originalEvent: { type: 'mouseup' } });
        fire('moveend', {});

        expect(readout.hidden).toBe(true);
    });
});
