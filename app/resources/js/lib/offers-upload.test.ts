import { describe, expect, it } from 'vite-plus/test';

import { offersUpload } from './offers-upload';

describe('offersUpload', () => {
    it('offers it to the owner while there is no good file', () => {
        expect(offersUpload(false, undefined)).toBe(true);
        expect(offersUpload(false, 'failed')).toBe(true);
        expect(offersUpload(false, 'importing')).toBe(false);
        expect(offersUpload(false, 'converting')).toBe(false);
        expect(offersUpload(true, 'ready')).toBe(false);
    });

    it('always offers to continue an unfinished upload, also beside a good file', () => {
        expect(offersUpload(false, 'uploading')).toBe(true);
        expect(offersUpload(true, 'uploading')).toBe(true);
    });
});
