import { expect, it } from 'vite-plus/test';

import { offersUpload } from './offers-upload';

it('offers a first file, a corrected one, and to continue an unfinished one', () => {
    expect(offersUpload(undefined)).toBe(true);
    expect(offersUpload('failed')).toBe(true);
    expect(offersUpload('ready')).toBe(true);
    expect(offersUpload('uploading')).toBe(true);
});

it('waits until the newest file is dealt with', () => {
    expect(offersUpload('importing')).toBe(false);
    expect(offersUpload('converting')).toBe(false);
});
