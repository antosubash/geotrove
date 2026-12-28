import { afterEach, describe, expect, it } from 'vite-plus/test';

import { t, tc, useTable } from '@/lib/i18n';

afterEach(() => useTable('en', {}));

describe('texts of the pages', () => {
    it('reads as written without a translation, with the values filled in', () => {
        expect(t('Hello, :name!', { name: 'Ada' })).toBe('Hello, Ada!');
        expect(tc(1, ':count file', ':count files')).toBe('1 file');
        expect(tc(0, ':count file', ':count files')).toBe('0 files');
    });

    it('uses the translation and its plural forms', () => {
        useTable('de', {
            'Hello, :name!': 'Hallo, :name!',
            ':count files': { '=0': 'Keine Dateien', one: ':count Datei', other: ':count Dateien' },
        });

        expect(t('Hello, :name!', { name: 'Ada' })).toBe('Hallo, Ada!');
        expect(tc(0, ':count file', ':count files')).toBe('Keine Dateien');
        expect(tc(1, ':count file', ':count files')).toBe('1 Datei');
        expect(tc(1200, ':count file', ':count files')).toBe('1.200 Dateien');
    });
});
