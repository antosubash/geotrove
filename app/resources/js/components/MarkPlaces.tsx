import { useRef, useState } from 'react';
import { flushSync } from 'react-dom';

import { t } from '@/lib/i18n';
import { between, boxOf, type Edges, MOST_PLACES, moved, resized } from '@/lib/places';

const STEPS: Record<string, [number, number]> = {
    ArrowLeft: [-0.01, 0],
    ArrowRight: [0.01, 0],
    ArrowUp: [0, -0.01],
    ArrowDown: [0, 0.01],
};

interface Props {
    places: Edges[];
    onChange: (places: Edges[]) => void;
    /** Gets the focus when the last place is removed. */
    onEmptied: () => void;
}

/** Lies over a photo. One finger or the mouse draws a place, two fingers still zoom the page. */
export default function MarkPlaces({ places, onChange, onEmptied }: Props) {
    const area = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<{ pointer: number; from: [number, number]; to: [number, number] } | null>(null);
    const draft = drawn && between(drawn.from, drawn.to);

    const at = (event: React.PointerEvent): [number, number] => {
        const { left, top, width, height } = area.current!.getBoundingClientRect();

        return [(event.clientX - left) / width, (event.clientY - top) / height];
    };
    const change = (index: number, place: Edges) =>
        onChange(places.map((other, number) => (number === index ? place : other)));
    const remove = (index: number) => {
        const left = places.filter((_, number) => number !== index);
        flushSync(() => onChange(left));
        if (left.length === 0) onEmptied();
        else area.current?.querySelectorAll('button')[Math.min(index, left.length - 1)]?.focus();
    };

    return (
        <div
            ref={area}
            className="absolute inset-0 cursor-crosshair touch-pinch-zoom select-none"
            onPointerDown={(event) => {
                if (event.target !== area.current || (event.pointerType === 'mouse' && event.button !== 0)) return;
                // A second finger zooms, so the first one was not drawing.
                if (!event.isPrimary) return setDrawn(null);
                if (places.length >= MOST_PLACES) return;
                area.current.setPointerCapture(event.pointerId);
                setDrawn({ pointer: event.pointerId, from: at(event), to: at(event) });
            }}
            onPointerMove={(event) => {
                if (event.pointerId === drawn?.pointer) setDrawn({ ...drawn, to: at(event) });
            }}
            onPointerUp={(event) => {
                if (event.pointerId !== drawn?.pointer) return;
                const place = between(drawn.from, at(event));
                setDrawn(null);
                if (place) onChange([...places, place]);
            }}
            onPointerCancel={() => setDrawn(null)}
        >
            {places.map((place, index) => (
                <button
                    // The places have no other name, and keep their order.
                    key={index}
                    type="button"
                    data-place
                    aria-label={t(
                        'Place :number of :count. Arrow keys move it, with Shift they change its size. Press to remove it.',
                        { number: index + 1, count: places.length },
                    )}
                    title={t('Remove')}
                    className="absolute border-2 border-white bg-black/60 outline-amber-400 focus-visible:outline-3"
                    style={boxOf(place)}
                    onClick={() => remove(index)}
                    onKeyDown={(event) => {
                        const step = STEPS[event.key];
                        if (step) change(index, (event.shiftKey ? resized : moved)(place, ...step));
                        else if (event.key === 'Delete' || event.key === 'Backspace') remove(index);
                        else return;
                        event.preventDefault();
                    }}
                />
            ))}
            {draft && (
                <span
                    aria-hidden
                    className="pointer-events-none absolute border-2 border-white bg-black/40"
                    style={boxOf(draft)}
                />
            )}
        </div>
    );
}
