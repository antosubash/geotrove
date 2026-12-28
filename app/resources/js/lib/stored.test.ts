import { afterEach, describe, expect, it } from 'vite-plus/test';

import { calendarDay } from '@/lib/day';
import { useTable } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';
import { coordinatesText } from '@/lib/map-tools';
import { authorName, columnType } from '@/lib/stored';

afterEach(() => useTable('en', {}));

describe('in German', () => {
    it('writes a day without moving it, whatever the time zone is', () => {
        useTable('de', {});
        const zone = process.env.TZ;
        // West of Greenwich, midnight in UTC is still the day before.
        process.env.TZ = 'America/New_York';

        expect(calendarDay('2026-12-28')).toBe('28.12.2026');
        process.env.TZ = zone;
    });

    it('writes coordinates with a decimal comma', () => {
        useTable('de', { N: 'N', E: 'O' });

        expect(coordinatesText({ lng: 16.37381, lat: 48.20817 })).toBe('48,2082° N, 16,3738° O');
    });

    it('reads the words that are stored in English', () => {
        useTable('de', {
            'and :count others': 'und :count weitere',
            'Not given on Zenodo': 'Auf Zenodo nicht angegeben',
            Real: 'Dezimalzahl',
        });

        expect(authorName('and 12 others')).toBe('und 12 weitere');
        expect(authorName('Andrew and 2 others Ltd')).toBe('Andrew and 2 others Ltd');
        expect(licenceName('Not given on Zenodo')).toBe('Auf Zenodo nicht angegeben');
        expect(columnType('Real')).toBe('Dezimalzahl');
        expect(columnType('Something new')).toBe('Something new');
    });
});
