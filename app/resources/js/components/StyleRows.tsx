/** Rows of a value, its colour and its name, for classes of a raster and values of a column. */

import { Button, Input } from '@fluxui-dev/react';
import { TrashIcon } from '@fluxui-dev/react/icons';

import { layerColour } from '@/lib/layer-colour';
import { MOST, type ClassDraft } from '@/lib/style';
import { t } from '@/lib/i18n';

export default function StyleRows({
    rows,
    value,
    add,
    onChange,
}: {
    rows: ClassDraft[];
    /** What the value of a row is called. */
    value: string;
    add: string;
    onChange: (rows: ClassDraft[]) => void;
}) {
    const change = (index: number, part: Partial<ClassDraft>) =>
        onChange(rows.map((row, other) => (other === index ? { ...row, ...part } : row)));

    return (
        <div className="flex flex-col gap-3">
            {rows.map((row, index) => (
                // Rows have no identity but their place, and hold no state of their own.
                <div key={index} className="flex items-center gap-2">
                    <ColourField
                        label={t('Colour :number', { number: index + 1 })}
                        value={row.colour}
                        onChange={(colour) => change(index, { colour })}
                    />
                    <Input
                        aria-label={`${value} ${index + 1}`}
                        placeholder={value}
                        value={row.value}
                        onChange={(event) => change(index, { value: event.target.value })}
                    />
                    <Input
                        aria-label={t('Name :number', { number: index + 1 })}
                        placeholder={t('Name')}
                        maxLength={100}
                        value={row.label}
                        onChange={(event) => change(index, { label: event.target.value })}
                    />
                    <Button
                        variant="ghost"
                        icon={TrashIcon}
                        aria-label={t('Remove row :number', { number: index + 1 })}
                        onClick={() => onChange(rows.filter((_, other) => other !== index))}
                    />
                </div>
            ))}
            {rows.length < MOST && (
                <Button
                    className="self-start"
                    onClick={() => onChange([...rows, { value: '', colour: layerColour(rows.length), label: '' }])}
                >
                    {add}
                </Button>
            )}
        </div>
    );
}

export function ColourField({
    label,
    value,
    onChange,
}: {
    label: string;
    value: string;
    onChange: (colour: string) => void;
}) {
    return (
        <input
            type="color"
            aria-label={label}
            title={label}
            value={value}
            onChange={(event) => onChange(event.target.value)}
            className="h-10 w-12 shrink-0 cursor-pointer rounded-lg border border-zinc-200 bg-white p-1 dark:border-zinc-700 dark:bg-zinc-800"
        />
    );
}
