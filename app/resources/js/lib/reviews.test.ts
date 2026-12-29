import { expect, test } from 'vite-plus/test';

import { type Review, withoutWaiting } from './reviews';

const review: Review = {
    id: 'r',
    group: 'Reviewers',
    asks: { kind: 'publish', project: 'Lakes' },
    note: null,
    created_at: '2026-12-29T12:00:00Z',
    approved: null,
    answer: null,
    decided_by: null,
    decided_at: null,
};

test('a saved change ends a review that waits, and leaves a decision', () => {
    expect(withoutWaiting(review)?.has_ended).toBe(true);
    const refused = { ...review, approved: false };
    expect(withoutWaiting(refused)).toBe(refused);
    expect(withoutWaiting(null)).toBeNull();
});
