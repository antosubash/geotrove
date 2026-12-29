import { describe, expect, it } from 'vite-plus/test';

import { embedLines } from './embed-lines';

describe('embedLines', () => {
    it('keeps a title from ending its attribute', () => {
        const lines = embedLines('https://example.org/embed/datasets/1', 'A "title" <script>', '300');

        expect(lines).toContain('title="A &quot;title&quot; &lt;script&gt;"');
        expect(lines).toContain('height="300"');
    });
});
