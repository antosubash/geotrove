import { expect, test } from 'vite-plus/test';

import { datasetId } from '@/lib/dataset-address';

const ID = '01890000-0000-7000-8000-000000000000';

test.each([
    [`https://geo.example.org/datasets/${ID}`, ID],
    [`  https://geo.example.org/datasets/${ID.toUpperCase()}/versions/2?page=1 `, ID],
    [ID, ID],
    [`https://geo.example.org/versions/${ID}`, null],
    [`https://geo.example.org/datasets/${ID}0`, null],
    ['Snow depth', null],
    ['', null],
])('finds the id in %s', (address, id) => {
    expect(datasetId(address)).toBe(id);
});
