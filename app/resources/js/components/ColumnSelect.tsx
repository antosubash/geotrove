import { Select } from '@fluxui-dev/react';

import type { Column } from '@/lib/chart-editor';
import { t } from '@/lib/i18n';

/** A column by its place in the list, because its name can be anything, also one that differs only in its spaces. */
export default function ColumnSelect({
    label,
    columns,
    value,
    onChange,
}: {
    label: string;
    columns: Column[];
    value: string | undefined;
    onChange: (column: Column) => void;
}) {
    const chosen = columns.findIndex(({ name }) => name === value);

    return (
        <Select
            label={label}
            // A column that this version does not have any more is shown as none, not as the first.
            placeholder={t('Choose a column')}
            value={chosen < 0 ? '' : String(chosen)}
            onValueChange={(index) => {
                const column = columns[Number(index)];
                if (column) onChange(column);
            }}
        >
            {columns.map((column, index) => (
                <Select.Option key={index} value={String(index)}>
                    {column.name}
                </Select.Option>
            ))}
        </Select>
    );
}
