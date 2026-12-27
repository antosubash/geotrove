import { describe, expect, it } from 'vite-plus/test';

import { citation, doiAddress } from './cite';

const dataset = { title: 'Snow depth', owner: 'Ada Lovelace', authors: [] as string[], source_doi: null };
const version = {
    number: 1,
    released_at: '2026-03-01T12:00:00Z',
    withdrawn_at: null,
    address: 'https://geotrove.example/datasets/d1/versions/1',
};

describe('citation', () => {
    it('names the owner when the dataset has no authors', () => {
        expect(citation(dataset, version, 'Geotrove')).toBe(
            'Ada Lovelace (2026). Snow depth (Version 1). Geotrove. https://geotrove.example/datasets/d1/versions/1',
        );
    });

    it('names all authors, and adds the DOI of the source, which leads to the original and not to this version', () => {
        const imported = { ...dataset, authors: ['Lovelace, Ada', 'Hopper, Grace'], source_doi: '10.5281/zenodo.1<a>' };

        expect(citation(imported, { ...version, number: 2 }, 'Geotrove')).toBe(
            'Lovelace, Ada; Hopper, Grace (2026). Snow depth (Version 2). Geotrove. https://geotrove.example/datasets/d1/versions/1. Source: https://doi.org/10.5281/zenodo.1%3Ca%3E',
        );
    });

    it('gives everyone the same year, wherever their browser is', () => {
        expect(citation(dataset, { ...version, released_at: '2025-12-31T23:59:00Z' }, 'Geotrove')).toContain('(2025)');
        expect(citation(dataset, { ...version, released_at: '2026-01-01T00:01:00Z' }, 'Geotrove')).toContain('(2026)');
    });

    it('cites nothing that others cannot open', () => {
        expect(citation(dataset, { ...version, released_at: null }, 'Geotrove')).toBeNull();
        expect(citation(dataset, { ...version, withdrawn_at: '2026-04-01T00:00:00Z' }, 'Geotrove')).toBeNull();
    });
});

it('keeps the slash of a DOI', () => {
    expect(doiAddress('10.5281/zenodo.1')).toBe('https://doi.org/10.5281/zenodo.1');
});
