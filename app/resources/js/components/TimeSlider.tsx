/** Chooses which map of a NetCDF file is on the page: its variable and its time step. */

import { Button, Select, Text } from '@fluxui-dev/react';
import { useEffect } from 'react';

import type { MapAt, Variable } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';

/** How long a map is seen while playing, once it is there. */
const SEEN = 700;

type TimeSliderProps = {
    series: Variable[];
    at: MapAt;
    /** Whether the map of `at` is on the screen, which playing waits for. */
    drawn: boolean;
    playing: boolean;
    onPlaying: (playing: boolean) => void;
    onChange: (at: MapAt) => void;
};

export default function TimeSlider({ series, at, drawn, playing, onPlaying, onChange }: TimeSliderProps) {
    const variable = series[at.variable]!;
    const count = variable.times.length;
    const time = variable.times[at.step] ?? (count > 1 ? `${at.step + 1} / ${count}` : null);
    const name = [variable.title, variable.unit].filter(Boolean).join(', ');
    const go = (step: number) => onChange({ variable: at.variable, step });

    useEffect(() => {
        if (!playing || !drawn) return;
        const timer = setTimeout(() => {
            if (at.step + 1 < count) go(at.step + 1);
            else onPlaying(false);
        }, SEEN);

        return () => clearTimeout(timer);
    }, [playing, drawn, at.variable, at.step]);

    // Nobody sees a map that plays on a page out of sight.
    useEffect(() => {
        const stop = () => {
            if (document.hidden) onPlaying(false);
        };
        document.addEventListener('visibilitychange', stop);

        return () => document.removeEventListener('visibilitychange', stop);
    }, []);

    const move = (step: number) => {
        // The buttons at the ends stay able to have the focus, so they are pressed and do nothing.
        if (step < 0 || step >= count) return;
        onPlaying(false);
        go(step);
    };

    return (
        <div className="flex flex-col gap-3">
            {series.length > 1 && (
                <Select
                    label={t('Variable')}
                    value={String(at.variable)}
                    onValueChange={(chosen) => {
                        onPlaying(false);
                        const next = Number(chosen);
                        // The same time, where the other variable has it.
                        const step = series[next]!.times.indexOf(variable.times[at.step] ?? null);
                        onChange({ variable: next, step: Math.max(step, 0) });
                    }}
                >
                    {series.map((other, index) => (
                        <Select.Option key={index} value={String(index)}>
                            {other.title}
                        </Select.Option>
                    ))}
                </Select>
            )}
            {/* Not read out while playing, which would never stop talking. */}
            <Text className="wrap-anywhere" role="status" aria-live={playing ? 'off' : 'polite'}>
                {time ? t('The map shows :name at :time.', { name, time }) : t('The map shows :name.', { name })}
            </Text>
            {count > 1 && (
                <>
                    <input
                        type="range"
                        className="h-11 w-full accent-zinc-800 dark:accent-zinc-200"
                        aria-label={t('Time step')}
                        aria-valuetext={time ?? undefined}
                        min={0}
                        max={count - 1}
                        value={at.step}
                        onChange={(event) => move(Number(event.target.value))}
                    />
                    <div className="flex flex-wrap gap-3">
                        <Button
                            aria-disabled={at.step === 0}
                            className="aria-disabled:opacity-50"
                            onClick={() => move(at.step - 1)}
                        >
                            {t('Step back')}
                        </Button>
                        <Button
                            onClick={() => {
                                if (!playing && at.step === count - 1) go(0);
                                onPlaying(!playing);
                            }}
                        >
                            {playing ? t('Pause') : t('Play')}
                        </Button>
                        <Button
                            aria-disabled={at.step === count - 1}
                            className="aria-disabled:opacity-50"
                            onClick={() => move(at.step + 1)}
                        >
                            {t('Step on')}
                        </Button>
                    </div>
                </>
            )}
        </div>
    );
}
