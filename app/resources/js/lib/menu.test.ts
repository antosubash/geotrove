import { describe, expect, it } from 'vite-plus/test';

import { initials } from '@/components/ui/Avatar';

import { isCurrent } from './menu';

describe('the menu', () => {
    it('marks the page one is on, and the pages under it', () => {
        expect(isCurrent('/datasets', '/datasets')).toBe(true);
        expect(isCurrent('/datasets/12?step=2', '/datasets')).toBe(true);
        expect(isCurrent('/access-requests?view=decided', '/access-requests?view=waiting')).toBe(true);
        expect(isCurrent('/datasets-of-others', '/datasets')).toBe(false);
        expect(isCurrent('/catalog', '/datasets')).toBe(false);
    });

    it('shortens a name to two letters', () => {
        expect(initials('Ada Lovelace')).toBe('AL');
        expect(initials('  Grace Brewster Hopper ')).toBe('GB');
        expect(initials('axe')).toBe('Ax');
        expect(initials('Ö')).toBe('Ö');
        expect(initials('')).toBe('');
    });
});
