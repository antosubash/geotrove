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
    const form = useForm({ longitude_column: from.chosen?.[0] ?? '', latitude_column: from.chosen?.[1] ?? '' });
    const { data, errors, processing } = form;

    function choose(event: React.SubmitEvent) {
        event.preventDefault();
        form.post(`/versions/${id}/coordinates`, { preserveScroll: true });
    }

    return (
        <form onSubmit={choose} className="flex flex-col items-start gap-3 self-stretch">
            <Text>{t('Choose the columns that hold longitude and latitude, in degrees.')}</Text>
            <div className="grid w-full grid-cols-1 gap-3 sm:grid-cols-2">
                {(['longitude_column', 'latitude_column'] as const).map((part) => (
                    <Select
                        key={part}
                        label={part === 'longitude_column' ? t('Longitude column') : t('Latitude column')}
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
            <Button
                type="submit"
                variant="primary"
                disabled={processing || !data.longitude_column || !data.latitude_column}
            >
                {t('Make points')}
            </Button>
        </form>
    );
}
