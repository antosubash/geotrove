/** Lets who may upload say which columns of a table hold longitude and latitude, where their names do not. */

import { Button, Select, Text } from '@fluxui-dev/react';
import { useForm } from '@inertiajs/react';

import { t } from '@/lib/i18n';

export interface TableColumns {
    columns: string[];
    /** Longitude and latitude, if they were chosen before. */
    chosen: [string, string] | null;
}

export default function PickColumns({ id, from }: { id: string; from: TableColumns }) {
    // A file of a correction may have lost a column that was chosen.
    const before = (place: 0 | 1) => {
        const name = from.chosen?.[place];

        return name !== undefined && from.columns.includes(name) ? name : '';
    };
    const form = useForm({ longitude: before(0), latitude: before(1) });
    const { data, errors, processing } = form;

    function choose(event: React.SubmitEvent) {
        event.preventDefault();
        form.post(`/versions/${id}/coordinates`, { preserveScroll: true });
    }

    return (
        <form onSubmit={choose} className="flex flex-col items-start gap-3 self-stretch">
            <Text>{t('Choose the columns that hold longitude and latitude, in degrees.')}</Text>
            <div className="grid w-full grid-cols-1 gap-3 sm:grid-cols-2">
                {(['longitude', 'latitude'] as const).map((part) => (
                    <Select
                        key={part}
                        label={part === 'longitude' ? t('Longitude column') : t('Latitude column')}
                        placeholder={t('Choose a column')}
                        value={data[part]}
                        error={errors[part]}
                        onValueChange={(name) => form.setData(part, name as string)}
                    >
                        {from.columns.map((name) => (
                            <Select.Option key={name} value={name}>
                                {name}
                            </Select.Option>
                        ))}
                    </Select>
                ))}
            </div>
            <Button type="submit" variant="primary" disabled={processing || !data.longitude || !data.latitude}>
                {t('Make points')}
            </Button>
        </form>
    );
}
