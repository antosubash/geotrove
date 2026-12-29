import { describe, expect, it } from 'vite-plus/test';

import { latestOnly } from './latest-only';

describe('drawing one change at a time', () => {
    it('ends at the last one asked for', async () => {
        const drawn: number[] = [];
        const done: (() => void)[] = [];
        const settled: number[] = [];
        const ask = latestOnly<number>(
            (value) => new Promise((resolve) => (drawn.push(value), done.push(resolve))),
            (value) => settled.push(value),
        );
        ask(1);
        ask(2);
        ask(3);
        expect(drawn).toEqual([1]);
        done[0]!();
        await new Promise((resolve) => setTimeout(resolve));
        expect(drawn).toEqual([1, 3]);
        expect(settled).toEqual([]);
        done[1]!();
        await new Promise((resolve) => setTimeout(resolve));
        expect(settled).toEqual([3]);
    });
});
