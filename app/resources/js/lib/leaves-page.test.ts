import { expect, it } from 'vite-plus/test';

import { leavesPage } from './leaves-page';

const here = 'https://example.org/datasets/1';
const visit = (method: string, path: string, only: string[] = []) => ({ method, url: new URL(path, here), only });

it('takes another page, another version and logging out as leaving', () => {
    expect(leavesPage(visit('get', '/catalog'), here)).toBe(true);
    expect(leavesPage(visit('get', '/datasets/1?version=2'), here)).toBe(true);
    expect(leavesPage(visit('get', '/datasets/1'), here)).toBe(true);
    expect(leavesPage(visit('post', '/logout'), here)).toBe(true);
});

it('lets the page ask again for its own parts, and its forms send', () => {
    expect(leavesPage(visit('get', '/datasets/1', ['latest']), here)).toBe(false);
    expect(leavesPage(visit('post', '/datasets/1/grants'), here)).toBe(false);
    expect(leavesPage(visit('delete', '/datasets/1/grants/2'), here)).toBe(false);
    expect(leavesPage(visit('put', '/datasets/1'), here)).toBe(false);
});
