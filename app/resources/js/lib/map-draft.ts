/** A draft of a map, story or dashboard while its author works on it: what they can do with it, and how it is saved. */

import type { ChartKind, ChartPart } from '@/lib/chart';
import type { Choice } from '@/lib/choice';
import type { MapVersion } from '@/lib/dataset-map';
import type { ContentLayer, PhotoPart, Source } from '@/lib/presentation';

/** A content as the draft holds it. The server refuses fields that it does not know, so all are sent back. */
export interface Draft {
    title: string;
    summary: string;
    layers: ContentLayer[];
    view: MapVersion['bounds'] | null;
    /** Only a story has any. */
    sections?: ContentSection[];
    /** Only a dashboard has any. */
    tiles?: ContentTile[];
    /** Only a dashboard has one. */
    choice?: Choice | null;
}

export interface ContentSection {
    id: string;
    text: string;
    view: MapVersion['bounds'] | null;
    /** The ids of the layers that the map shows here. */
    shown: string[];
    /** By the id of a layer. */
    steps: Record<string, number>;
    chart: ChartPart | null;
    photo: PhotoPart | null;
}

export interface ContentTile {
    id: string;
    type: ChartKind | 'text' | 'map';
    title: string | null;
    width: 'half' | 'full';
    /** Only of a text. */
    text: string;
    /** Of a number, bars or a line, and only of them. */
    chart: ChartPart | null;
}

/** What the server says to a changed draft. */
export type Answer =
    | { kind: 'saved'; revision: number; content: Draft }
    /** Changed elsewhere since it was opened. */
    | { kind: 'changed' }
    | { kind: 'refused'; errors: Record<string, string> }
    /** The server answered that it could not do it. */
    | { kind: 'failed' };

export interface Saving {
    content: Draft;
    /** Only when this is `saved` has the server all of the content. */
    state: 'saved' | 'saving' | 'retrying' | 'changed' | 'refused';
    /** Why the content was refused. */
    errors: string[];
}

/** How long the author has to stop for, and how long a failed request waits. */
const PAUSE = 800;
const AGAIN = 5000;

/**
 * Saves a draft as it changes, one request at a time. What changes meanwhile goes with the next one, and nothing that
 * the author did is replaced by the answer: only new parts take the ids that the server gave them.
 */
export function createSaver({
    content,
    revision,
    send,
    onSaved,
}: {
    content: Draft;
    revision: number;
    /** Throws if no answer came, so that nobody knows whether the server has the content. */
    send: (content: Draft, revision: number) => Promise<Answer>;
    /** Hears of each content that the server has stored, and its revision. */
    onSaved?: (content: Draft, revision: number) => void;
}) {
    let saving: Saving = { content, state: 'saved', errors: [] };
    let stored = content;
    let base = revision;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let busy = false;
    let stopped = false;
    // Sent without an answer. It goes again as it was, so that the server can tell that it has it already.
    let unanswered: Draft | undefined;
    const listeners = new Set<() => void>();
    // By the id from the server, what the page called the part before.
    const keys = new Map<string, string>();

    const set = (next: Partial<Saving>) => {
        saving = { ...saving, ...next };
        listeners.forEach((listener) => listener());
    };
    const later = (wait: number) => {
        clearTimeout(timer);
        timer = setTimeout(() => void save(), wait);
    };

    const save = async () => {
        clearTimeout(timer);
        if (stopped || busy || saving.state === 'changed') return;
        if (!unanswered && saving.content === stored) return;
        busy = true;
        const sent = unanswered ?? saving.content;
        let answer: Answer;
        try {
            answer = await send(sent, base);
        } catch {
            busy = false;
            if (stopped) return;
            unanswered = sent;
            set({ state: 'retrying' });
            later(AGAIN);
            return;
        }
        busy = false;
        if (stopped) return;
        unanswered = undefined;

        if (answer.kind === 'failed') {
            // What was changed meanwhile may be what puts it right, so it goes next.
            set({ state: 'retrying' });
            later(AGAIN);
        } else if (answer.kind === 'changed') {
            set({ state: 'changed', errors: [] });
        } else if (answer.kind === 'refused') {
            // What was changed meanwhile may be what puts it right.
            if (saving.content === sent) set({ state: 'refused', errors: [...new Set(Object.values(answer.errors))] });
            else later(PAUSE);
        } else {
            base = answer.revision;
            const given = idsOf(answer.content);
            const names = new Map(idsOf(sent).map((id, index) => [id, given[index]!]));
            names.forEach((name, id) => {
                if (name !== id) keys.set(name, keys.get(id) ?? id);
            });
            const unchanged = saving.content === sent;
            const current = unchanged ? answer.content : renamed(saving.content, names);
            stored = unchanged ? current : answer.content;
            set({ content: current, state: unchanged ? 'saved' : 'saving', errors: [] });
            onSaved?.(answer.content, answer.revision);
            if (!unchanged) later(PAUSE);
        }
    };

    return {
        get: () => saving,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        change: (update: (content: Draft) => Draft) => {
            const next = update(saving.content);
            if (next === saving.content) return;
            if (saving.state === 'changed') {
                set({ content: next });
            } else {
                set({ content: next, state: saving.state === 'retrying' ? 'retrying' : 'saving', errors: [] });
                later(PAUSE);
            }
        },
        /** Saves at once what waits, as when the network is back. */
        flush: () => void save(),
        /** For a page that is there, again after `stop`. */
        start: () => void (stopped = false),
        /** For a page that has gone: what its author left unsaved is not sent behind their back. */
        stop: () => {
            stopped = true;
            clearTimeout(timer);
        },
        /** What the page calls a part, which stays the same when the server gives it an id. */
        key: (id: string) => keys.get(id) ?? id,
    };
}

/**
 * The ids of all parts, in an order that the answer to saving keeps. A new kind of part with an id belongs here and in
 * `renamed`.
 */
function idsOf({ layers, sections = [], tiles = [], choice }: Draft): string[] {
    const parts = [...sections, ...tiles];
    const charts = parts.flatMap(({ chart }) => (chart ? [chart] : []));

    const photos = sections.flatMap(({ photo }) => (photo ? [photo] : []));

    return [...layers, ...parts, ...charts, ...photos, ...(choice ? [choice] : [])].map(({ id }) => id);
}

/** The content with other ids, also where a section names a layer. */
function renamed(content: Draft, names: Map<string, string>): Draft {
    const name = (id: string) => names.get(id) ?? id;
    const part = <T extends { id: string; chart: ChartPart | null }>(one: T): T => ({
        ...one,
        id: name(one.id),
        chart: one.chart && { ...one.chart, id: name(one.chart.id) },
    });
    const { sections, tiles, choice } = content;

    return {
        ...content,
        layers: content.layers.map((layer) => ({ ...layer, id: name(layer.id) })),
        ...(sections && {
            sections: sections.map((section) => ({
                ...part(section),
                photo: section.photo && { ...section.photo, id: name(section.photo.id) },
                shown: section.shown.map(name),
                steps: Object.fromEntries(Object.entries(section.steps).map(([id, step]) => [name(id), step])),
            })),
        }),
        ...(tiles && { tiles: tiles.map(part) }),
        ...(choice && { choice: { ...choice, id: name(choice.id) } }),
    };
}

let added = 0;

/** An id for a new part, which the server replaces with one of its own when it stores it. */
export function newId(): string {
    added += 1;

    return `new-${added}`;
}

/** A new layer of a dataset, as the dataset looks. */
export function layerFor({ version_id }: Source): ContentLayer {
    return {
        id: newId(),
        version_id,
        title: null,
        style: null,
        opacity: 1,
        shown: true,
        variable: 0,
        step: 0,
        off: [],
    };
}

/** What an offer of a newer version is worked out from. It is asked again when this changes. */
export function readingOf(layers: ContentLayer[]): string {
    return JSON.stringify(
        layers.map(({ version_id, style, variable, step, off }) => [version_id, style, variable, step, off]),
    );
}

/** A newer version of a layer's dataset, as the server offers it. */
export interface Offer {
    /** The version that the layer showed when this was said. */
    from: string;
    source: Source;
    take: Pick<ContentLayer, 'version_id' | 'style' | 'variable' | 'step' | 'off'>;
    /** How many time steps the layer's map has in the new file. */
    steps: number;
    left_out: string[];
}

/** What the server says about a newer version: an offer, or that it has no map, being a table. */
export type Newer = Offer | { from: string; no_map: number };

/** The draft with a layer on the newer version. A section's time step that the new file has no map for is dropped. */
export function takeVersion(draft: Draft, id: string, { take, steps }: Offer): Draft {
    const fits = ([layer, step]: [string, number]) => layer !== id || step < steps;

    return {
        ...draft,
        layers: draft.layers.map((layer) => (layer.id === id ? { ...layer, ...take } : layer)),
        ...(draft.sections && {
            sections: draft.sections.map((section) => ({
                ...section,
                steps: Object.fromEntries(Object.entries(section.steps).filter(fits)),
            })),
        }),
    };
}

/** The list with one entry at another place. The same list if there is no such place. */
export function moved<T>(list: T[], from: number, to: number): T[] {
    if (to < 0 || to >= list.length || from === to) return list;
    const next = [...list];
    next.splice(to, 0, ...next.splice(from, 1));

    return next;
}

/** What is on the screen, as a view of a content: a map can be moved around the world and beyond the poles. */
export function viewOf([west, south, east, north]: MapVersion['bounds']): MapVersion['bounds'] {
    const latitude = (value: number) => Math.min(90, Math.max(-90, value));
    if (east - west >= 360) return [-180, latitude(south), 180, latitude(north)];
    const turns = 360 * Math.ceil(((west + east) / 2 - 180) / 360);

    return [west - turns, latitude(south), east - turns, latitude(north)];
}

/** The names that are switched off after one of them was switched on or off. */
export function switched(off: string[], name: string, on: boolean): string[] {
    const others = off.filter((one) => one !== name);

    return on ? others : [...others, name];
}
