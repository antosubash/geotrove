import { Select } from '@fluxui-dev/react';

/** The licence of a collection of photos. The server says what can be chosen. */
export default function PhotoLicence({ choices, defaultValue }: { choices: string[]; defaultValue?: string }) {
    return (
        <Select
            name="licence"
            label="Licence"
            description="It holds for every photo in the collection."
            placeholder="Choose a licence"
            defaultValue={defaultValue}
            required
        >
            {choices.map((licence) => (
                <Select.Option key={licence} value={licence}>
                    {licence}
                </Select.Option>
            ))}
        </Select>
    );
}
