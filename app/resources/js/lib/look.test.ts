import { describe, expect, it } from 'vite-plus/test';

import { fieldsFor, lookFrom } from './look';

const applied = { min: 1000000, max: 1000012, ramp: 'viridis' as const };

describe('fieldsFor', () => {
    it('shows six digits', () => {
        expect(fieldsFor({ min: 176.08061218262, max: 758.64349365234 })).toEqual({ min: '176.081', max: '758.643' });
    });

    it('shows all digits where six would make both ends look the same', () => {
        expect(fieldsFor({ min: 10000004, max: 10000049 })).toEqual({ min: '10000004', max: '10000049' });
    });
});

describe('lookFrom', () => {
    it('keeps the exact value of a field that was not touched', () => {
        expect(lookFrom(applied, { min: '1000000', max: '1000020' })).toEqual({ ...applied, max: 1000020 });
        const measured = { min: 176.08061218262, max: 758.64349365234, ramp: 'grey' as const };
        expect(lookFrom(measured, fieldsFor(measured))).toEqual(measured);
    });

    it('refuses a lowest value that is not below the highest, or an empty field', () => {
        expect(lookFrom(applied, { min: '5', max: '5' })).toBeNull();
        expect(lookFrom(applied, { min: '', max: '5' })).toBeNull();
    });

    it('takes a raster that holds one value as it is', () => {
        const flat = { min: 0, max: 0, ramp: 'magma' as const };

        expect(lookFrom(flat, fieldsFor(flat))).toEqual(flat);
    });
});
