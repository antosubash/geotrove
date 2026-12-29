import { expect, it } from 'vite-plus/test';

import { timeTick, timeTicks } from './chart-ticks';
import { useTable } from './i18n';

const DAY = 24 * 60 * 60 * 1000;

it('names a place on a time axis as precisely as its span needs', () => {
    useTable('de', {});
    const at = (time: string, days: number) => timeTick(Date.parse(time), days * DAY);

    expect(at('2024-01-01T00:00:00Z', 4000)).toBe('2024');
    expect(at('2024-07-01T00:00:00Z', 1000)).toBe('Juli 2024');
    expect(at('2024-01-01T00:00:00Z', 200)).toBe('Jan. 2024');
    expect(at('2024-01-09T00:00:00Z', 30)).toBe('9. Jan.');
    expect(at('2024-01-09T18:30:00Z', 1)).toBe('18:30');
    expect(at('2000-01-05T13:27:00Z', 8_000_000)).toBe('2000');
    expect(at('2024-03-15T00:00:00Z', 8_000_000)).toBe('2024');
    expect(at('-000099-01-01T00:00:00Z', 80_000)).toBe('100 v. Chr.');
});

it('marks round places of a time axis', () => {
    const marks = (from: string, to: string) =>
        timeTicks(Date.parse(from), Date.parse(to)).map((time) => new Date(time).toISOString().slice(0, 16));

    expect(marks('2023-01-01', '2023-12-31')).toEqual([
        '2023-01-01T00:00',
        '2023-04-01T00:00',
        '2023-07-01T00:00',
        '2023-10-01T00:00',
    ]);
    expect(marks('2024-01-01', '2024-04-01')).toEqual([
        '2024-01-01T00:00',
        '2024-02-01T00:00',
        '2024-03-01T00:00',
        '2024-04-01T00:00',
    ]);
    expect(marks('1951-03-01', '2019-01-01')).toEqual(['1960-01-01T00:00', '1980-01-01T00:00', '2000-01-01T00:00']);
    expect(marks('2024-02-27', '2024-03-02')).toHaveLength(5);
    expect(marks('2024-02-27T01:00Z', '2024-02-27T13:00Z')).toEqual([
        '2024-02-27T03:00',
        '2024-02-27T06:00',
        '2024-02-27T09:00',
        '2024-02-27T12:00',
    ]);
});

it('marks the ends of a span that has no round places, and a single time once', () => {
    const at = Date.parse('2024-02-27T01:00:00.200Z');

    expect(timeTicks(at, at + 300)).toEqual([at, at + 300]);
    expect(timeTicks(at, at)).toEqual([at]);
});
