/** The colours that a layer has on this map only. The dataset keeps its own. */

import { Button, Text } from '@fluxui-dev/react';
import { useId, useState } from 'react';

import LayerStyleFields from '@/components/LayerStyleFields';
import RasterStyleFields from '@/components/RasterStyleFields';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import type { ContentLayer } from '@/lib/presentation';
import { mapAt, restyled } from '@/lib/series';
import { draftFrom, previewOf, type Draft, type Style } from '@/lib/style';

type LayerColoursProps = {
    map: MapVersion;
    layer: ContentLayer;
    /** What the list calls the layer. */
    name: string;
    /** The values of a column of one layer of the file that the map shows now. */
    valuesInView: (sourceLayer: string) => (column: string) => string[];
    onChange: (style: Style | null) => void;
};

export default function LayerColours(props: LayerColoursProps) {
    const { map, layer, name, onChange } = props;
    const [open, setOpen] = useState(false);
    // Counted, so that the fields start again once the colours of the dataset are back.
    const [reset, setReset] = useState(0);
    const id = useId();
    const shown = mapAt({ ...map, style: layer.style ?? map.style }, layer);
    const editable = map.kind === 'vector' || shown.range !== null || map.classes;
    // A file that is drawn in its own colours has none to choose.
    if (!editable) return null;

    return (
        <div className="flex flex-col gap-3">
            <Button
                className="self-start"
                aria-label={t('Colours on this map: :title', { title: name })}
                aria-expanded={open}
                aria-controls={id}
                onClick={() => setOpen(!open)}
            >
                {t('Colours on this map')}
            </Button>
            {open && (
                <div id={id} className="flex flex-col gap-4">
                    <Fields
                        // Each variable has fields of its own.
                        key={`${layer.variable} ${reset}`}
                        {...props}
                        shown={shown}
                        onStyle={(style) => onChange(restyled(map, layer.style, layer.variable, style))}
                    />
                    {layer.style && (
                        <Button
                            variant="ghost"
                            className="self-start"
                            onClick={() => {
                                onChange(null);
                                setReset(reset + 1);
                            }}
                        >
                            {t('Use the colours of the dataset')}
                        </Button>
                    )}
                </div>
            )}
        </div>
    );
}

function Fields({
    shown,
    valuesInView,
    onStyle,
}: LayerColoursProps & { shown: MapVersion; onStyle: (style: Style) => void }) {
    // What is typed, which the layer takes as far as it makes a style.
    const [draft, setDraft] = useState<Draft>(() => draftFrom(shown));
    const change = (part: Partial<Draft>) => {
        const next = { ...draft, ...part };
        setDraft(next);
        const style = previewOf(next, shown);
        if (style) onStyle(style);
    };

    if (draft.kind !== 'vector') {
        return (
            <>
                <RasterStyleFields map={shown} draft={draft} onChange={change} />
                {!previewOf(draft, shown) && (
                    <Text role="status">
                        {draft.kind === 'ramp'
                            ? t('The lowest value must be below the highest.')
                            : t('Enter between 1 and 64 classes.')}
                    </Text>
                )}
            </>
        );
    }

    return draft.layers.map((one, index) => (
        <LayerStyleFields
            key={one.layer}
            layer={shown.layers[index]!}
            draft={one}
            valuesInView={valuesInView(one.layer)}
            onChange={(changed) =>
                change({ layers: draft.layers.map((other, place) => (place === index ? changed : other)) })
            }
        />
    ));
}
