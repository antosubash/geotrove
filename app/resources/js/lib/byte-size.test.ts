import { describe, expect, it } from 'vite-plus/test';

import { inUnit, toBytes } from '@/lib/byte-size';

describe('byte sizes', () => {
    it('shows a number of bytes in the largest unit that it fills, without rounding', () => {
        expect(inUnit('1000000000')).toEqual({ number: '1', unit: 'GB' });
        expect(inUnit('1500000000000')).toEqual({ number: '1.5', unit: 'TB' });
        expect(inUnit('1234567')).toEqual({ number: '1.234567', unit: 'MB' });
        expect(inUnit('500')).toEqual({ number: '0.0005', unit: 'MB' });
    });

    it('is empty without a value, and offers GB', () => {
        expect(inUnit(null)).toEqual({ number: '', unit: 'GB' });
    });

    it('turns what was typed back into bytes, also with a decimal comma', () => {
        expect(toBytes('1.5', 'GB')).toBe('1500000000');
        expect(toBytes('1,5', 'GB')).toBe('1500000000');
        expect(toBytes('2', 'TB')).toBe('2000000000000');
        expect(toBytes('0.0005', 'MB')).toBe('500');
    });

    it('sends on what is no number, so that the server says what is wrong', () => {
        expect(toBytes('soon', 'GB')).toBe('soon');
        expect(toBytes('0x10', 'GB')).toBe('0x10');
        expect(toBytes('1e3', 'TB')).toBe('1e3');
        // Fifteen hundred to some, one and a half to others: too much hangs on it to guess.
        expect(toBytes('1,500', 'MB')).toBe('1,500');
        expect(toBytes('0', 'GB')).toBe('0');
    });
});
