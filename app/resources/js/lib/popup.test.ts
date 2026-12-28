import { describe, expect, it, vi } from 'vite-plus/test';

import { popupContent } from './popup';

vi.mock('maplibre-gl', () => ({ Popup: class {} }));

describe('popupContent', () => {
    it('shows markup in a name or a value as plain text', () => {
        const element = () => ({ children: [] as unknown[], className: '', textContent: '', append: vi.fn() });
        const made: ReturnType<typeof element>[] = [];
        vi.stubGlobal('document', {
            createElement: () => {
                made.push(element());
                return made.at(-1);
            },
        });
        const markup = '<img src=x onerror=alert(1)>';

        popupContent([markup, 'missing'], { [markup]: markup });

        // `textContent` only, so nothing is read as HTML.
        expect(made.map((one) => one.textContent)).toEqual(['', markup, markup, 'missing', '–']);
        expect(made.some((one) => 'innerHTML' in one)).toBe(false);
    });
});
