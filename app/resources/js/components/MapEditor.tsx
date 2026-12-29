/** Where the author of a map puts its datasets together. It saves what they do as they go. */

import { Head } from '@inertiajs/react';
import type { ReactNode } from 'react';

import DraftMap from '@/components/DraftMap';
import { DraftChanged, DraftStatus, DraftTexts } from '@/components/DraftParts';
import type { MapVersion } from '@/lib/dataset-map';
import { t } from '@/lib/i18n';
import type { Draft } from '@/lib/map-draft';
import type { Source } from '@/lib/presentation';
import { useDraft } from '@/lib/use-draft';
import type { Offer } from '@/lib/map-draft';

type MapEditorProps = {
    id: string;
    revision: number;
    content: Draft;
    /** The datasets of its layers that the author may open. */
    sources: Source[];
    /** What the map draws, by version. */
    maps: Record<string, MapVersion>;
    /** Only after the page asked for them. */
    choices?: Source[];
    /** What goes below the title, and what the author can do with the whole draft. */
    newer: Record<string, Offer>;
    heading: ReactNode;
    actions: (saved: boolean) => ReactNode;
};

export default function MapEditor(props: MapEditorProps) {
    const { id, sources, maps, newer, choices, heading, actions } = props;
    const { content, state, errors, change, key, stopAsking } = useDraft(id, props.revision, props.content);

    return (
        <>
            <Head title={content.title} />
            {heading}

            <DraftChanged state={state} stopAsking={stopAsking} />
            <DraftTexts
                title={content.title}
                summary={content.summary}
                description={t('Shown above the map. It may have headings, bold, italics, lists and links.')}
                onChange={(text) => change((draft) => ({ ...draft, ...text }))}
            />
            <DraftMap
                content={content}
                state={state}
                change={change}
                keyOf={key}
                sources={sources}
                maps={maps}
                newer={newer}
                choices={choices}
            />
            <DraftStatus state={state} errors={errors} />
            {actions(state === 'saved')}
        </>
    );
}
