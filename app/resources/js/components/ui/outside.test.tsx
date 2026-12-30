import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vite-plus/test';

import Checkbox from './Checkbox';
import Radio from './Radio';
import Select from './Select';

// A map on another website is drawn without Inertia, so there is no page to ask about refusals.
describe('fields outside the pages of the app', () => {
    it('are drawn all the same', () => {
        const html = renderToStaticMarkup(
            <>
                <Select name="variable" aria-label="Variable">
                    <Select.Option value="a">a</Select.Option>
                </Select>
                <Checkbox name="layer" label="places" />
                <Radio.Group name="choice" aria-label="Which">
                    <Radio value="a" label="A" />
                </Radio.Group>
            </>,
        );

        expect(html).toContain('places');
    });
});
