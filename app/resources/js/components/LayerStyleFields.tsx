import { Button, Checkbox, CheckboxGroup, Heading, Select, Text } from '@/components/ui';

import StyleRows, { ColourField } from '@/components/StyleRows';
import type { MapVersion } from '@/lib/dataset-map';
import { layerColour } from '@/lib/layer-colour';
import { MOST, type LayerDraft, type Mode } from '@/lib/style';
import { t } from '@/lib/i18n';

/** A column as a value of a list, so that no column is taken for "none". */
const column = (name: string) => (name ? `column:${name}` : 'none');
const named = (value: string) => (value === 'none' ? '' : value.slice('column:'.length));

/** The colour, label and popup of one layer of a vector file. */
export default function LayerStyleFields({
    layer,
    draft,
    valuesInView,
    onChange,
}: {
    layer: MapVersion['layers'][number];
    draft: LayerDraft;
    /** The values of a column of this layer that the map shows now. */
    valuesInView: (column: string) => string[];
    onChange: (draft: LayerDraft) => void;
}) {
    const change = (part: Partial<LayerDraft>) => onChange({ ...draft, ...part });
    const kind = layer.fields.find((field) => field.name === draft.by)?.type;
    const columns = (
        <>
            <Select.Option value="none">{t('None')}</Select.Option>
            {layer.fields.map((field) => (
                <Select.Option key={field.name} value={column(field.name)}>
                    {field.name}
                </Select.Option>
            ))}
        </>
    );
    const addValues = () => {
        const known = new Set(draft.stops.map((stop) => stop.value));
        const found = valuesInView(draft.by).filter((value) => !known.has(value));
        const rows = found.map((value, index) => ({
            value,
            colour: layerColour(draft.stops.length + index),
            label: '',
        }));
        change({ stops: [...draft.stops, ...rows].slice(0, MOST) });
    };

    return (
        <section className="flex flex-col gap-4" aria-label={t('Layer :name', { name: layer.name })}>
            <div className="flex items-center gap-3">
                <ColourField
                    label={t('Colour of :name', { name: layer.name })}
                    value={draft.colour}
                    onChange={(colour) => change({ colour })}
                />
                <Heading level={2} className="min-w-0 wrap-anywhere">
                    {layer.name}
                </Heading>
            </div>

            {layer.fields.length === 0 ? (
                <Text>{t('This layer has no columns to colour or label by.')}</Text>
            ) : (
                <>
                    <Select
                        label={t('Colour by')}
                        value={column(draft.by)}
                        onValueChange={(value) => {
                            const by = named(value);
                            const numbers = layer.fields.find((field) => field.name === by)?.type === 'number';
                            const mode: Mode = !by ? 'single' : numbers ? 'steps' : 'categories';
                            change({ by, mode, stops: [] });
                        }}
                    >
                        {columns}
                    </Select>
                    {kind === 'number' && (
                        <Select
                            label={t('Numbers are')}
                            value={draft.mode}
                            onValueChange={(mode) => change({ mode: mode as Mode })}
                        >
                            <Select.Option value="steps">{t('Steps: a colour from each number on')}</Select.Option>
                            <Select.Option value="categories">
                                {t('Categories: a colour for each number')}
                            </Select.Option>
                        </Select>
                    )}
                    {draft.by && (
                        <>
                            <StyleRows
                                rows={draft.stops}
                                value={draft.mode === 'steps' ? t('From') : t('Value')}
                                add={draft.mode === 'steps' ? t('Add step') : t('Add value')}
                                onChange={(stops) => change({ stops })}
                            />
                            {draft.mode === 'categories' && (
                                <Button className="self-start" variant="ghost" onClick={addValues}>
                                    {t('Add values that the map shows')}
                                </Button>
                            )}
                        </>
                    )}

                    <Select
                        label={t('Label')}
                        value={column(draft.label)}
                        onValueChange={(value) => change({ label: named(value) })}
                    >
                        {columns}
                    </Select>

                    <CheckboxGroup
                        label={t('Show on a tap')}
                        value={draft.popup}
                        onValueChange={(popup) => change({ popup })}
                    >
                        {layer.fields.map((field) => (
                            <Checkbox key={field.name} value={field.name} label={field.name} />
                        ))}
                    </CheckboxGroup>
                </>
            )}
        </section>
    );
}
