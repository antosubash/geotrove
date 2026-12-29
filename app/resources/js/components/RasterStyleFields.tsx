/** The colours of a raster: between two values, or a colour for each class. */

import { Input, Select, Text } from '@fluxui-dev/react';

import { RAMPS } from '@/components/DatasetMap';
import StyleRows from '@/components/StyleRows';
import type { MapVersion, Ramp } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import type { Draft } from '@/lib/style';

export default function RasterStyleFields({
    map,
    draft,
    onChange,
}: {
    map: MapVersion;
    draft: Draft;
    onChange: (part: Partial<Draft>) => void;
}) {
    return (
        <div className="flex flex-col gap-4">
            {map.range && map.classes && (
                <Select
                    label={t('Colour by')}
                    value={draft.kind}
                    onValueChange={(kind) => onChange({ kind: kind as Draft['kind'] })}
                >
                    <Select.Option value="ramp">{t('Value range')}</Select.Option>
                    <Select.Option value="classes">{t('Classes')}</Select.Option>
                </Select>
            )}
            {draft.kind === 'ramp' ? (
                <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
                    <Input
                        type="number"
                        step="any"
                        label={t('Lowest value')}
                        value={draft.min}
                        onChange={(event) => onChange({ min: event.target.value })}
                    />
                    <Input
                        type="number"
                        step="any"
                        label={t('Highest value')}
                        value={draft.max}
                        onChange={(event) => onChange({ max: event.target.value })}
                    />
                    {map.ramp && (
                        <Select
                            label={t('Colours')}
                            value={draft.ramp}
                            onValueChange={(ramp) => onChange({ ramp: ramp as Ramp })}
                        >
                            {Object.entries(RAMPS).map(([value, { name }]) => (
                                <Select.Option key={value} value={value}>
                                    {t(name)}
                                </Select.Option>
                            ))}
                        </Select>
                    )}
                    <Input
                        type="number"
                        step="any"
                        label={t('Hidden value')}
                        description={t('Pixels with this value are not drawn, such as a background.')}
                        value={draft.hidden}
                        onChange={(event) => onChange({ hidden: event.target.value })}
                    />
                </div>
            ) : (
                <>
                    <Text>{t('Values without a class are not drawn.')}</Text>
                    <StyleRows
                        rows={draft.classes}
                        value={t('Value')}
                        add={t('Add class')}
                        onChange={(classes) => onChange({ classes })}
                    />
                </>
            )}
        </div>
    );
}
