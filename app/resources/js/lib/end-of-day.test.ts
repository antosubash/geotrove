import { describe, expect, it } from 'vite-plus/test';

import { dateField, endOfDay, startOfDay, today, tomorrow } from './end-of-day';

describe('endOfDay', () => {
    it('gives the last moment of the chosen day where the owner is', () => {
        const end = new Date(endOfDay('2027-03-05'));

        expect([end.getFullYear(), end.getMonth(), end.getDate()]).toEqual([2027, 2, 5]);
        expect([end.getHours(), end.getMinutes(), end.getSeconds()]).toEqual([23, 59, 59]);
    });

    it('leaves no end date empty, so that access has no end', () => {
        expect(endOfDay('')).toBe('');
    });

    it('passes on what is not a date, for the server to refuse', () => {
        expect(endOfDay('200000-01-01')).toBe('200000-01-01');
    });
});

describe('startOfDay', () => {
    it('gives the first moment of the chosen day where the owner is, and back', () => {
        const start = startOfDay('2027-03-05');

        expect(new Date(start)).toEqual(new Date(2027, 2, 5, 0, 0, 0));
        expect(dateField(start)).toBe('2027-03-05');
    });

    it('leaves no date empty', () => {
        expect(startOfDay('')).toBe('');
        expect(dateField(null)).toBe('');
    });
});

describe('tomorrow', () => {
    it('is the next day, also in the next month', () => {
        expect(tomorrow(new Date(2027, 0, 31, 23, 30))).toBe('2027-02-01');
    });
});

describe('today', () => {
    it('is the day where the owner is, as a date field writes it', () => {
        expect(today(new Date(2027, 0, 9, 23, 30))).toBe('2027-01-09');
    });
});
