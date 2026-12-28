import { expect, it } from 'vite-plus/test';

import { between, moved, resized } from '@/lib/places';

it('takes a place that was drawn in any direction, and cuts it at the edge', () => {
    expect(between([0.5, 0.75], [0.25, 0.5])).toEqual([0.25, 0.5, 0.5, 0.75]);
    expect(between([0.75, 0.5], [1.5, -1])).toEqual([0.75, 0, 1, 0.5]);
});

it('takes a tap for no place', () => {
    expect(between([0.5, 0.5], [0.501, 0.9])).toBeNull();
});

it('moves a place without changing its size', () => {
    expect(moved([0.25, 0.25, 0.5, 0.5], 0.25, -0.125)).toEqual([0.5, 0.125, 0.75, 0.375]);
    expect(moved([0.5, 0.5, 0.75, 0.75], 1, 1)).toEqual([0.75, 0.75, 1, 1]);
});

it('never makes a place without a size, or one outside the photo', () => {
    const [left, top, right, bottom] = resized([0.5, 0.5, 0.75, 0.75], -1, 1);
    expect([left, top, bottom]).toEqual([0.5, 0.5, 1]);
    expect(right).toBeGreaterThan(left);
});
