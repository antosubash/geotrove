import { expect, test } from 'vite-plus/test';

import { levels, needsConfirmation, STAYS } from './openness';

test('a dataset without a project is closed or public', () => {
    expect(levels('', { project: '', agreed: '', mayOpenFurther: true })).toEqual(['', 'public']);
});

test('a dataset that leaves its project is held back', () => {
    expect(levels('', { project: 'a', agreed: 'public', mayOpenFurther: true })).toEqual(['']);
});

test('someone who may not put datasets into the project any more can only close it further', () => {
    const now = { project: STAYS, agreed: 'shared', mayOpenFurther: false } as const;
    expect(levels(STAYS, now)).toEqual(['', 'shared']);
    expect(levels('b', now)).toEqual(['', 'shared', 'public']);
});

test('going public is confirmed, also when the project changes, but not again', () => {
    const now = { project: 'a', agreed: 'public', mayOpenFurther: true } as const;
    expect(needsConfirmation('a', 'public', now)).toBe(false);
    expect(needsConfirmation('b', 'public', now)).toBe(true);
    expect(needsConfirmation('b', 'shared', now)).toBe(false);
    expect(needsConfirmation('a', 'public', { ...now, agreed: 'shared' })).toBe(true);
});
