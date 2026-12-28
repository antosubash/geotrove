import { Select } from '@fluxui-dev/react';

/** The licence of a collection of photos. The server says what can be chosen. */
export default function PhotoLicence({ choices, defaultValue }: { choices: string[]; defaultValue?: string }) {
    return (
        <Select
            name="licence"
            label="Licence"
            description="It holds for every photo in the collection. Once the collection is public, everyone sees the checked photos, unless all rights are reserved or the licence is unknown."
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
