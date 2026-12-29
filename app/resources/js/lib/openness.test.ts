import { expect, test } from 'vite-plus/test';

import {
    dateAfter,
    entersPublic,
    levels,
    needsConfirmation,
    offersDate,
    offersFinding,
    reachesEveryone,
    setsDate,
    STAYS,
} from './openness';

test('a dataset without a project has no members to open it to', () => {
    expect(levels('', { project: '', agreed: '', date: '', mayOpenFurther: true })).toEqual(['', 'internal', 'public']);
});

test('a dataset that leaves its project is held back', () => {
    expect(levels('', { project: 'a', agreed: 'public', date: '', mayOpenFurther: true })).toEqual(['']);
});

test('someone who may not put datasets into the project any more can only close it further', () => {
    const now = { project: STAYS, agreed: 'shared', date: '', mayOpenFurther: false } as const;
    expect(levels(STAYS, now)).toEqual(['', 'shared']);
    expect(levels('b', now)).toEqual(['', 'shared', 'internal', 'public']);
});

test('opening to all staff or to everyone is confirmed, also when the project changes, but not again', () => {
    const now = { project: 'a', agreed: 'public', date: '', mayOpenFurther: true } as const;
    expect(needsConfirmation('a', 'public', '', now)).toBe(false);
    expect(needsConfirmation('b', 'public', '', now)).toBe(true);
    expect(needsConfirmation('b', 'shared', '', now)).toBe(false);
    expect(needsConfirmation('a', 'public', '', { ...now, agreed: 'shared' })).toBe(true);
    expect(needsConfirmation('a', 'internal', '', now)).toBe(false);
    expect(needsConfirmation('b', 'internal', '', now)).toBe(true);
    expect(needsConfirmation('a', 'internal', '', { ...now, agreed: 'shared' })).toBe(true);
    expect(needsConfirmation('a', 'public', '', { ...now, agreed: 'internal' })).toBe(true);
});

test('a new date is confirmed, and so is an old one once the dataset is closed further or moves', () => {
    const now = { project: 'a', agreed: 'internal', date: '2027-03-05', mayOpenFurther: true } as const;
    expect(needsConfirmation('a', 'internal', '2027-03-05', now)).toBe(false);
    expect(needsConfirmation('a', 'internal', '', now)).toBe(false);
    expect(needsConfirmation('a', 'internal', '2027-03-06', now)).toBe(true);
    expect(needsConfirmation('a', 'shared', '2027-03-05', now)).toBe(true);
    expect(needsConfirmation('b', '', '2027-03-05', now)).toBe(true);
    expect(setsDate('a', 'public', '2027-03-06', now)).toBe(false);
});

test('a date is offered where the owner may open the dataset further', () => {
    const now = { project: 'a', agreed: 'shared', date: '', mayOpenFurther: true } as const;
    expect(offersDate('a', 'shared', now)).toBe(true);
    expect(offersDate('a', 'public', now)).toBe(false);
    expect(offersDate('', '', now)).toBe(false);
    expect(offersDate('a', 'shared', { ...now, mayOpenFurther: false })).toBe(false);
});

test('closing a dataset further needs no confirmation, also with a date', () => {
    const now = { project: STAYS, agreed: 'shared', date: '2027-03-05', mayOpenFurther: false } as const;
    expect(dateAfter(STAYS, '', now.date, now)).toBe('');
    expect(needsConfirmation(STAYS, '', dateAfter(STAYS, '', now.date, now), now)).toBe(false);
    expect(dateAfter(STAYS, 'internal', now.date, now)).toBe(now.date);
    // One that was just typed, or that goes to another project, is meant.
    expect(dateAfter(STAYS, '', '2027-04-01', now)).toBe('2027-04-01');
    expect(dateAfter('b', '', now.date, now)).toBe(now.date);
});

test('everyone can be let find a dataset that is not public, where the owner may open it further', () => {
    const now = { project: 'a', agreed: '', date: '', mayOpenFurther: true } as const;
    expect(offersFinding('a', '', false, now)).toBe(true);
    expect(offersFinding('a', 'internal', false, now)).toBe(true);
    expect(offersFinding('a', 'public', true, now)).toBe(false);
    expect(offersFinding('', '', true, now)).toBe(false);
    expect(offersFinding('', '', false, { ...now, project: '' })).toBe(true);
});

test('someone who may not open it further can only switch finding off', () => {
    const now = { project: STAYS, agreed: '', date: '', mayOpenFurther: false } as const;
    expect(offersFinding(STAYS, '', false, now)).toBe(false);
    expect(offersFinding(STAYS, '', true, now)).toBe(true);
    expect(offersFinding('b', '', false, now)).toBe(true);
});

test('what everyone gets for the first time or sooner is told apart from what they have or lose', () => {
    const now = { project: '', agreed: '', date: '2027-03-05', mayOpenFurther: true } as const;
    expect(reachesEveryone('public', '', false, now, false)).toBe(true);
    expect(reachesEveryone('', '2027-03-04', false, now, false)).toBe(true);
    expect(reachesEveryone('', '2027-03-05', false, now, false)).toBe(false);
    expect(reachesEveryone('internal', '2027-03-06', false, now, false)).toBe(false);
    expect(reachesEveryone('', '2027-03-06', false, { ...now, date: '' }, false)).toBe(true);
    expect(reachesEveryone('', '', true, now, false)).toBe(true);
    expect(reachesEveryone('', '', true, now, true)).toBe(false);
    expect(reachesEveryone('internal', '2027-03-04', true, { ...now, agreed: 'public' }, false)).toBe(false);
});

test('a move into a public project counts only from one that is not', () => {
    const now = { project: 'a', agreed: 'public', date: '', mayOpenFurther: true } as const;
    expect(entersPublic('b', true, now, false)).toBe(true);
    expect(entersPublic('b', true, now, true)).toBe(false);
    expect(entersPublic('b', false, now, false)).toBe(false);
    expect(entersPublic('a', true, now, false)).toBe(false);
    expect(entersPublic('b', true, { ...now, project: '' }, false)).toBe(false);
});
