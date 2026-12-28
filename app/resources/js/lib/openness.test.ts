import { expect, test } from 'vite-plus/test';

import { levels, needsConfirmation, STAYS } from './openness';

test('a dataset without a project has no members to open it to', () => {
    expect(levels('', { project: '', agreed: '', mayOpenFurther: true })).toEqual(['', 'internal', 'public']);
});

test('a dataset that leaves its project is held back', () => {
    expect(levels('', { project: 'a', agreed: 'public', mayOpenFurther: true })).toEqual(['']);
});

test('someone who may not put datasets into the project any more can only close it further', () => {
    const now = { project: STAYS, agreed: 'shared', mayOpenFurther: false } as const;
    expect(levels(STAYS, now)).toEqual(['', 'shared']);
    expect(levels('b', now)).toEqual(['', 'shared', 'internal', 'public']);
});

test('opening to all staff or to everyone is confirmed, also when the project changes, but not again', () => {
    const now = { project: 'a', agreed: 'public', mayOpenFurther: true } as const;
    expect(needsConfirmation('a', 'public', now)).toBe(false);
    expect(needsConfirmation('b', 'public', now)).toBe(true);
    expect(needsConfirmation('b', 'shared', now)).toBe(false);
    expect(needsConfirmation('a', 'public', { ...now, agreed: 'shared' })).toBe(true);
    expect(needsConfirmation('a', 'internal', now)).toBe(false);
    expect(needsConfirmation('b', 'internal', now)).toBe(true);
    expect(needsConfirmation('a', 'internal', { ...now, agreed: 'shared' })).toBe(true);
    expect(needsConfirmation('a', 'public', { ...now, agreed: 'internal' })).toBe(true);
});
