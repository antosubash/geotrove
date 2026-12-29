import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { described, showValues } from './raster-values';

const popups = vi.hoisted(() => [] as { calls: string[] }[]);

vi.mock('maplibre-gl', () => ({
    Popup: class {
        calls: string[] = [];
        constructor() {
            popups.push(this);
        }
        setLngLat() {
            this.calls.push('place');
            return this;
        }
        setDOMContent() {
            return this;
        }
        addTo() {
            this.calls.push('open');
            return this;
        }
        private closed: (() => void)[] = [];
        on(_event: string, listener: () => void) {
            this.closed.push(listener);
        }
        off(_event: string, listener: () => void) {
            this.closed = this.closed.filter((other) => other !== listener);
        }
        getElement() {
            return { contains: () => false };
        }
        remove() {
            this.closed.forEach((listener) => listener());
            this.calls.push('remove');
        }
    },
}));

/** A map that only knows clicks and keys. */
function fakeMap() {
    const handlers: Record<string, (event: unknown) => void> = {};
    const listen = (name: string, handler: (event: unknown) => void) => (handlers[name] = handler);
    const place = { wrap: () => ({ lng: 15.5, lat: 48.25 }) };
    const focus = vi.fn();
    const close = showValues(
        {
            on: listen,
            once: listen,
            getCenter: () => place,
            getCanvas: () => ({ addEventListener: listen, focus }),
        } as never,
        'v1',
        () => null,
    );

    return {
        close,
        focus,
        click: (detail: number) => handlers.click({ lngLat: place, originalEvent: { detail } }),
        press: (key: string) => handlers.keydown({ key, preventDefault() {} }),
    };
}

describe('showValues', () => {
    const answer = { ok: true, status: 200, json: async () => ({ inside: true, values: [1], bands: 1 }) };
    const asked = vi.fn(async (_address: string, _options: { signal: AbortSignal }) => answer);

    beforeEach(() => {
        popups.length = 0;
        asked.mockClear();
        vi.stubGlobal('fetch', asked);
        vi.stubGlobal('document', {
            createElement: () => ({ setAttribute() {}, append() {}, replaceChildren() {} }),
        });
    });
    afterEach(() => vi.unstubAllGlobals());

    it('places the popup again once the answer has made it larger', async () => {
        fakeMap().click(1);
        await vi.waitFor(() => expect(popups[0].calls).toEqual(['place', 'open', 'place']));
        expect(asked.mock.calls[0][0]).toBe('/versions/v1/values/15.5/48.25');
    });

    it('leaves the focus where it is when the map closes the popup', () => {
        vi.stubGlobal('document', { createElement: () => ({ setAttribute() {} }), activeElement: null });
        const map = fakeMap();
        map.click(1);
        map.close();
        expect(popups[0].calls).toContain('remove');
        expect(map.focus).not.toHaveBeenCalled();
    });

    it('says when two-step sign-in must be set up first', async () => {
        const box = { setAttribute() {}, textContent: '' };
        vi.stubGlobal('document', { createElement: () => box });
        asked.mockResolvedValueOnce({ ...answer, ok: false, status: 403 });
        fakeMap().click(1);
        await vi.waitFor(() => expect(box.textContent).toContain('two-step sign-in'));
    });

    it('asks with Enter about the middle, and with no other key', () => {
        const map = fakeMap();
        map.press('a');
        expect(asked).not.toHaveBeenCalled();
        map.press('Enter');
        expect(asked).toHaveBeenCalledOnce();
    });

    it('gives up an answer that a newer click or a double click replaces', () => {
        const map = fakeMap();
        map.click(1);
        map.click(1);
        expect(asked.mock.calls.map(([, { signal }]) => signal.aborted)).toEqual([true, false]);
        map.click(2);
        expect(asked).toHaveBeenCalledTimes(2);
        expect(asked.mock.calls[1][1].signal.aborted).toBe(true);
        expect(popups.at(-1)!.calls).toContain('remove');
    });
});

describe('described', () => {
    it('names the bands of a file with several', () => {
        expect(described({ inside: true, values: [0.1], bands: 1 }, null)).toEqual({ Value: '0.1' });
        expect(described({ inside: true, values: [7, null, 0], bands: 3 }, null)).toEqual({
            'Band 1': '7',
            'Band 2': 'No data',
            'Band 3': '0',
        });
    });

    it('says when there is no value', () => {
        expect(described({ inside: false, values: [], bands: 1 }, null)).toEqual({ Value: 'Outside the raster' });
        expect(described({ inside: true, values: [null, null, null], bands: 3 }, null)).toEqual({ Value: 'No data' });
    });

    it('says which bands the map has not', () => {
        expect(described({ inside: true, values: [5], bands: 7 }, null)).toEqual({
            'Band 1': '5',
            'Other bands': '6, not on the map',
        });
    });

    it('adds the name of a class', () => {
        const classes = [
            { value: 3, colour: '#00ff00', label: 'Forest' },
            { value: 4, colour: '#0000ff', label: null },
        ];
        const value = (value: number) =>
            described({ inside: true, values: [value], bands: 1 }, { type: 'classes', classes });
        expect([value(3), value(4), value(5)]).toEqual([{ Value: '3 (Forest)' }, { Value: '4' }, { Value: '5' }]);
    });
});
