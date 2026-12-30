/** A card in a list that its author puts in order: by dragging with a mouse, or with arrows for fingers and keys. */

import { Bars2Icon } from '@heroicons/react/16/solid';
import { ChevronDownIcon, ChevronUpIcon, TrashIcon } from '@heroicons/react/20/solid';
import { Button, Card, Heading } from '@/components/ui';
import { type ReactNode, useState } from 'react';

import { t } from '@/lib/i18n';

/** What is being dragged in one list, by its place in it. */
export function useDragOrder(onMove: (from: number, to: number) => void) {
    const [dragged, setDragged] = useState<number>();

    return { dragged, setDragged, onMove };
}

type SortableCardProps = {
    name: string;
    drag: ReturnType<typeof useDragOrder>;
    /** Its place in the list as it is stored. */
    index: number;
    /** The places that the arrows move it to. */
    up: number;
    down: number;
    count: number;
    onRemove: () => void;
    children: ReactNode;
};

export default function SortableCard({ name, drag, index, up, down, count, onRemove, children }: SortableCardProps) {
    const { dragged, setDragged, onMove } = drag;
    const isPlace = (place: number) => place >= 0 && place < count;

    return (
        <li
            onDragOver={(event) => dragged !== undefined && event.preventDefault()}
            onDrop={(event) => {
                event.preventDefault();
                if (dragged !== undefined) onMove(dragged, index);
                setDragged(undefined);
            }}
        >
            <Card size="sm" className="flex min-w-0 flex-col gap-3">
                <div className="flex items-center gap-2">
                    {/* For a mouse. Fingers and keys have the arrows. */}
                    <span
                        aria-hidden="true"
                        draggable
                        onDragStart={(event) => {
                            event.dataTransfer.setData('text/plain', name);
                            setDragged(index);
                        }}
                        onDragEnd={() => setDragged(undefined)}
                        className="hidden cursor-grab p-1 text-zinc-400 pointer-fine:block"
                    >
                        <Bars2Icon className="size-4" />
                    </span>
                    <Heading level={3} className="min-w-0 flex-1 wrap-anywhere">
                        {name}
                    </Heading>
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={ChevronUpIcon}
                        aria-label={t('Move :title up', { title: name })}
                        disabled={!isPlace(up)}
                        onClick={() => onMove(index, up)}
                    />
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={ChevronDownIcon}
                        aria-label={t('Move :title down', { title: name })}
                        disabled={!isPlace(down)}
                        onClick={() => onMove(index, down)}
                    />
                    <Button
                        size="sm"
                        variant="ghost"
                        icon={TrashIcon}
                        aria-label={t('Remove :title', { title: name })}
                        onClick={onRemove}
                    />
                </div>
                {children}
            </Card>
        </li>
    );
}
