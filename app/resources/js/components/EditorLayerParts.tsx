/** Which part of a dataset a layer of a map shows: a variable and time step, or some layers of its file. */

import { Checkbox, Select } from '@fluxui-dev/react';
import { useId } from 'react';

import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import { switched } from '@/lib/map-draft';
import type { ContentLayer } from '@/lib/presentation';
import { stepFor, timeOf } from '@/lib/series';

type EditorLayerPartsProps = {
    map: MapVersion;
    layer: ContentLayer;
    onChange: (change: Partial<ContentLayer>) => void;
};

export default function EditorLayerParts({ map, layer, onChange }: EditorLayerPartsProps) {
    const stepId = useId();
    const series = map.series ?? [];
    const variable = series[layer.variable];
    const times = variable?.times ?? [];
    const time = variable ? timeOf(variable, layer.step) : null;

    return (
        <>
            {series.length > 1 && (
                <Select
                    label={t('Variable')}
                    value={String(layer.variable)}
                    onValueChange={(chosen) => {
                        const next = Number(chosen);
                        onChange({ variable: next, step: stepFor(series, layer, next) });
                    }}
                >
                    {series.map((variable, index) => (
                        <Select.Option key={`${variable.name} ${variable.level}`} value={String(index)}>
                            {[variable.title, variable.unit].filter(Boolean).join(', ')}
                        </Select.Option>
                    ))}
                </Select>
            )}
            {times.length > 1 && (
                <div className="flex flex-col gap-1 text-sm font-medium text-zinc-800 dark:text-zinc-100">
                    <div className="flex justify-between gap-3">
                        <label htmlFor={stepId}>{t('Time step')}</label>
                        <span className="text-zinc-500 tabular-nums dark:text-zinc-300">{time}</span>
                    </div>
                    <input
                        id={stepId}
                        type="range"
                        min={0}
                        max={times.length - 1}
                        value={layer.step}
                        aria-valuetext={time ?? undefined}
                        onChange={(event) => onChange({ step: Number(event.target.value) })}
                        className="h-6 w-full cursor-pointer accent-zinc-900 dark:accent-white"
                    />
                </div>
            )}
            {map.kind === 'vector' && map.layers.length > 1 && (
                <fieldset className="flex flex-col gap-2">
                    <legend className="mb-2 text-sm font-medium text-zinc-800 dark:text-zinc-100">
                        {t('Parts of the file')}
                    </legend>
                    {map.layers.map(({ name }) => (
                        <Checkbox
                            key={name}
                            label={<span className="flex min-h-6 items-center wrap-anywhere">{name}</span>}
                            checked={!layer.off.includes(name)}
                            onCheckedChange={(on) => onChange({ off: switched(layer.off, name, on) })}
                        />
                    ))}
                </fieldset>
            )}
        </>
    );
}
