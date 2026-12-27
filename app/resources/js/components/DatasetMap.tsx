import { Button, Callout, Input, Select, Text } from '@fluxui-dev/react';
import { useEffect, useRef, useState } from 'react';

import type { Look, MapVersion, Ramp } from '@/lib/dataset-map';
import { layerColour } from '@/lib/layer-colour';

type Loaded = typeof import('@/lib/dataset-map');

const RAMPS: Record<Ramp, { name: string; gradient: string }> = {
    viridis: { name: 'Viridis', gradient: 'linear-gradient(to right, #440154, #3b528b, #21918c, #5ec962, #fde725)' },
    magma: { name: 'Magma', gradient: 'linear-gradient(to right, #000004, #51127c, #b73779, #fc8961, #fcfdbf)' },
    grey: { name: 'Grey', gradient: 'linear-gradient(to right, #000000, #ffffff)' },
};

/** Give it the version's id as its `key`, so that another version starts afresh. */
export default function DatasetMap({ version }: { version: MapVersion }) {
    const element = useRef<HTMLDivElement>(null);
    const drawn = useRef<{ library: Loaded; map: Awaited<ReturnType<Loaded['createDatasetMap']>> }>(null);
    const [problem, setProblem] = useState<'ended' | 'failed' | null>(null);
    // The page asks again while a newer upload converts, and the map stays as it is then.
    const opened = useRef(version);

    useEffect(() => {
        let left = false;
        let remove: (() => void) | undefined;
        const open = async () => {
            // Only pages with a map download the library.
            const library = await import('@/lib/dataset-map');
            if (left || !element.current) {
                return;
            }
            let removed = false;
            const map = await library.createDatasetMap(element.current, opened.current, {
                onEnded: () => {
                    removed = true;
                    drawn.current = null;
                    setProblem('ended');
                },
            });
            remove = () => {
                if (!removed) map.remove();
            };
            if (left) {
                remove();
                return;
            }
            drawn.current = { library, map };
        };
        open().catch((error: unknown) => {
            reportError(error);
            setProblem('failed');
        });

        return () => {
            left = true;
            drawn.current = null;
            remove?.();
        };
    }, []);

    if (problem === 'ended') {
        return (
            <Callout variant="danger" heading="Your access to this dataset has ended">
                <Text>If you have been signed out instead, sign in and open this page again.</Text>
            </Callout>
        );
    }
    if (problem === 'failed') {
        return <Callout variant="warning" heading="The map cannot be shown in this browser" />;
    }

    return (
        <div className="flex flex-col gap-4">
            <div
                ref={element}
                role="region"
                aria-label="Map of the dataset"
                className="h-[60dvh] min-h-72 w-full overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-700"
            />
            {version.range && (
                <Colours
                    range={version.range}
                    withRamp={version.ramp}
                    onChange={(look) => drawn.current?.library.setLook(drawn.current.map, version, look)}
                />
            )}
            {version.layers.length > 0 && <Legend layers={version.layers} />}
        </div>
    );
}

/** Which values the colours run between, and which colours those are. */
function Colours({
    range,
    withRamp,
    onChange,
}: {
    range: { min: number; max: number };
    withRamp: boolean;
    onChange: (look: Look) => void;
}) {
    const [min, setMin] = useState(() => rounded(range.min));
    const [max, setMax] = useState(() => rounded(range.max));
    const [ramp, setRamp] = useState<Ramp>('viridis');
    const [wrong, setWrong] = useState(false);

    const apply = (ramp: Ramp) => {
        const look = { min: Number(min), max: Number(max), ramp };
        const usable = min !== '' && max !== '' && look.min < look.max;
        setWrong(!usable);
        if (usable) onChange(look);
    };

    return (
        <form
            className="flex flex-col gap-3"
            onSubmit={(event) => {
                event.preventDefault();
                apply(ramp);
            }}
        >
            {withRamp && <div className="h-3 rounded" style={{ background: RAMPS[ramp].gradient }} />}
            <div className="grid grid-cols-2 items-end gap-3 sm:grid-cols-[1fr_1fr_1fr_auto]">
                <Input
                    type="number"
                    step="any"
                    label="Lowest value"
                    value={min}
                    onChange={(event) => setMin(event.target.value)}
                />
                <Input
                    type="number"
                    step="any"
                    label="Highest value"
                    value={max}
                    onChange={(event) => setMax(event.target.value)}
                />
                {withRamp && (
                    <Select
                        label="Colours"
                        value={ramp}
                        onValueChange={(value) => {
                            setRamp(value as Ramp);
                            apply(value as Ramp);
                        }}
                    >
                        {Object.entries(RAMPS).map(([value, { name }]) => (
                            <Select.Option key={value} value={value}>
                                {name}
                            </Select.Option>
                        ))}
                    </Select>
                )}
                <Button type="submit">Apply</Button>
            </div>
            {wrong && <Text role="alert">The lowest value must be below the highest.</Text>}
        </form>
    );
}

function Legend({ layers }: { layers: MapVersion['layers'] }) {
    return (
        <ul className="flex flex-wrap gap-x-4 gap-y-1">
            {layers.map((layer, index) => (
                <li key={layer.name} className="flex min-w-0 items-center gap-2">
                    <span className="size-3 shrink-0 rounded-full" style={{ background: layerColour(index) }} />
                    <Text className="wrap-anywhere">{layer.name}</Text>
                </li>
            ))}
        </ul>
    );
}

/** Six digits are enough to read, and the server keeps the exact values until others are applied. */
function rounded(value: number): string {
    return String(Number(value.toPrecision(6)));
}
