import { Input, Select } from '@fluxui-dev/react';
import { useState } from 'react';

/** Common open licences, written as a Zenodo import writes them, so that the same one reads the same. */
const COMMON: Record<string, string> = {
    'CC0 1.0': 'Anyone may use the data for anything, without naming you.',
    'CC BY 4.0': 'Anyone may use and change the data, also to earn money, if they name you.',
    'CC BY-SA 4.0': 'Like CC BY, and what they make from it must be shared under the same licence.',
    'CC BY-NC 4.0': 'Anyone may use and change the data if they name you, but not to earn money.',
    'ODbL 1.0': 'For databases. Anyone may use them if they name you and share changed databases the same way.',
};

const OTHER = 'other';

/** The licence of a dataset: a common one with what it allows, or any other in the owner's words. */
export default function LicenceField({ defaultValue = '' }: { defaultValue?: string }) {
    const [choice, setChoice] = useState(defaultValue === '' || defaultValue in COMMON ? defaultValue : OTHER);
    const other = choice === OTHER;

    return (
        <div className="flex flex-col gap-6">
            <Select
                // Only the field that holds the licence has its name, so that one value is sent.
                name={other ? undefined : 'licence'}
                label="Licence"
                description={COMMON[choice] ?? 'Under which terms others may use the data.'}
                placeholder="Choose a licence"
                value={choice}
                onValueChange={setChoice}
                required
            >
                {Object.keys(COMMON).map((licence) => (
                    <Select.Option key={licence} value={licence}>
                        {licence}
                    </Select.Option>
                ))}
                <Select.Option value={OTHER}>Another licence</Select.Option>
            </Select>
            {other && (
                <Input
                    name="licence"
                    label="Name of the licence"
                    description="Or the terms in a few words."
                    defaultValue={defaultValue in COMMON ? '' : defaultValue}
                    maxLength={255}
                    required
                />
            )}
        </div>
    );
}
