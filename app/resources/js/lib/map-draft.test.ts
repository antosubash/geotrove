import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import {
    createSaver,
    layerFor,
    moved,
    readingOf,
    switched,
    takeVersion,
    viewOf,
    type Answer,
    type Draft,
} from './map-draft';
import type { Source } from './presentation';

const source = (version_id: string): Source => ({
    version_id,
    dataset_id: `dataset of ${version_id}`,
    title: version_id,
    number: 1,
    licence: 'CC-BY-4.0',
});

const empty: Draft = { title: 'Rain', summary: '', layers: [], view: null };

/** A server that gives each new layer an id of its own, and answers when the test says so. */
function server() {
    const sent: { content: Draft; revision: number }[] = [];
    const answers: { resolve: (answer: Answer) => void; reject: (error: Error) => void }[] = [];
    const send = (content: Draft, revision: number) => {
        sent.push({ content, revision });
        return new Promise<Answer>((resolve, reject) => answers.push({ resolve, reject }));
    };
    const accept = async () => {
        const { content, revision } = sent.at(-1)!;
        const layers = content.layers.map((layer) => ({ ...layer, id: layer.id.replace('new-', 'id-') }));
        answers.at(-1)!.resolve({ kind: 'saved', revision: revision + 1, content: { ...content, layers } });
        await vi.advanceTimersByTimeAsync(0);
    };

    return { sent, answers, send, accept };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe('saving a draft while its author works on it', () => {
    it('sends the last of several quick changes, once', async () => {
        const { sent, send, accept } = server();
        const saver = createSaver({ content: empty, revision: 3, send });
        saver.change((draft) => ({ ...draft, title: 'R' }));
        saver.change((draft) => ({ ...draft, title: 'Rai' }));
        expect(saver.get().state).toBe('saving');
        await vi.advanceTimersByTimeAsync(800);

        expect(sent).toEqual([{ content: { ...empty, title: 'Rai' }, revision: 3 }]);
        await accept();
        expect(saver.get().state).toBe('saved');
    });

    it('keeps one request at a time, and then sends what changed meanwhile with the new ids', async () => {
        const { sent, send, accept } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, layers: [layerFor(source('a'))] }));
        await vi.advanceTimersByTimeAsync(800);
        const first = sent[0].content.layers[0].id;
        saver.change((draft) => ({ ...draft, layers: [...draft.layers, layerFor(source('b'))] }));
        await vi.advanceTimersByTimeAsync(800);
        expect(sent).toHaveLength(1);

        await accept();
        await vi.advanceTimersByTimeAsync(800);
        expect(sent).toHaveLength(2);
        expect(sent[1].revision).toBe(1);
        const [a, b] = sent[1].content.layers;
        expect(a.id).toBe(first.replace('new-', 'id-'));
        expect(b.id).toMatch(/^new-/);
        // The page knows a layer by the same key before and after it got its id.
        expect(saver.key(a.id)).toBe(first);
    });

    it('tries again after a failure, and says so', async () => {
        const { sent, answers, send, accept } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        answers[0].reject(new Error('offline'));
        await vi.advanceTimersByTimeAsync(0);
        expect(saver.get().state).toBe('retrying');

        await vi.advanceTimersByTimeAsync(5000);
        expect(sent).toHaveLength(2);
        await accept();
        expect(saver.get().state).toBe('saved');
    });

    it('sends a request that got no answer again as it was, and only then what changed since', async () => {
        const { sent, answers, send, accept } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        answers[0].reject(new Error('the answer got lost'));
        await vi.advanceTimersByTimeAsync(0);
        saver.change((draft) => ({ ...draft, title: 'Hail' }));
        await vi.advanceTimersByTimeAsync(5000);

        expect(sent[1]).toEqual(sent[0]);
        await accept();
        await vi.advanceTimersByTimeAsync(800);
        expect(sent[2]).toMatchObject({ content: { title: 'Hail' }, revision: 1 });
        await accept();
        expect(saver.get()).toMatchObject({ state: 'saved', content: { title: 'Hail' } });
    });

    it('sends what there is by then after the server answered that it failed', async () => {
        const { sent, answers, send } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        answers[0].resolve({ kind: 'failed' });
        await vi.advanceTimersByTimeAsync(0);
        expect(saver.get().state).toBe('retrying');
        saver.change((draft) => ({ ...draft, title: 'Hail' }));
        await vi.advanceTimersByTimeAsync(5000);

        expect(sent[1]).toMatchObject({ content: { title: 'Hail' } });
    });

    it('sends nothing more after its page has gone', async () => {
        const { sent, answers, send } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        saver.stop();
        answers[0].reject(new Error('offline'));
        await vi.advanceTimersByTimeAsync(20_000);
        saver.flush();

        expect(sent).toHaveLength(1);
    });

    it('sends nothing more once the draft was changed elsewhere', async () => {
        const { sent, answers, send } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        answers[0].resolve({ kind: 'changed' });
        await vi.advanceTimersByTimeAsync(0);
        saver.change((draft) => ({ ...draft, title: 'Hail' }));
        await vi.advanceTimersByTimeAsync(10_000);

        expect(sent).toHaveLength(1);
        expect(saver.get().state).toBe('changed');
    });

    it('shows why a draft was refused, and sends the next change', async () => {
        const { sent, answers, send } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change((draft) => ({ ...draft, title: '' }));
        await vi.advanceTimersByTimeAsync(800);
        answers[0].resolve({ kind: 'refused', errors: { 'content.title': 'Enter a title.' } });
        await vi.advanceTimersByTimeAsync(10_000);
        expect(saver.get()).toMatchObject({ state: 'refused', errors: ['Enter a title.'] });
        expect(sent).toHaveLength(1);

        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        await vi.advanceTimersByTimeAsync(800);
        expect(sent).toHaveLength(2);
    });

    it('tells its listeners and hands on what was stored', async () => {
        const { send, accept } = server();
        const onSaved = vi.fn();
        const saver = createSaver({ content: empty, revision: 0, send, onSaved });
        const listener = vi.fn();
        saver.subscribe(listener);
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        expect(listener).toHaveBeenCalled();
        await vi.advanceTimersByTimeAsync(800);
        await accept();

        expect(onSaved).toHaveBeenCalledWith({ ...empty, title: 'Snow' }, 1);
    });
});

describe('the ids that the server gives the parts of a story or a dashboard', () => {
    const chart = (id: string) => ({ id, version_id: 'a', question: { layer: 1 } });
    const content: Draft = {
        ...empty,
        layers: [layerFor(source('a'))],
        sections: [{ id: 'new-s', text: '', view: null, shown: [], steps: {}, chart: chart('new-sc'), photo: null }],
        tiles: [{ id: 'new-t', type: 'number', title: null, width: 'half', text: '', chart: chart('new-tc') }],
    };
    const layer = content.layers[0].id;
    content.sections![0].shown = [layer];
    content.sections![0].steps = { [layer]: 2 };

    /** As the server does: every new id changes, also where a section names a layer. */
    const stored = (sent: Draft) => JSON.parse(JSON.stringify(sent).replaceAll('"new-', '"id-')) as Draft;

    it('are taken into what changed meanwhile', async () => {
        const { sent, answers, send } = server();
        const saver = createSaver({ content: empty, revision: 0, send });
        saver.change(() => content);
        await vi.advanceTimersByTimeAsync(800);
        saver.change((draft) => ({ ...draft, title: 'Snow' }));
        answers[0].resolve({ kind: 'saved', revision: 1, content: stored(sent[0].content) });
        await vi.advanceTimersByTimeAsync(800);

        expect(sent[1].content).toEqual({ ...stored(content), title: 'Snow' });
        const { sections, tiles, layers } = sent[1].content;
        // The page goes on knowing each part by what it called it first.
        expect(saver.key(layers[0].id)).toBe(layer);
        expect(saver.key(sections![0].id)).toBe('new-s');
        expect(saver.key(sections![0].chart!.id)).toBe('new-sc');
        expect(saver.key(tiles![0].id)).toBe('new-t');
        expect(saver.key(tiles![0].chart!.id)).toBe('new-tc');
    });
});

describe('what the author does with layers', () => {
    it('adds a dataset as the dataset looks', () => {
        expect(layerFor(source('a'))).toMatchObject({
            version_id: 'a',
            title: null,
            style: null,
            opacity: 1,
            shown: true,
            variable: 0,
            step: 0,
            off: [],
        });
        expect(layerFor(source('a')).id).not.toBe(layerFor(source('a')).id);
    });

    it('moves one, and leaves the list as it is at its ends', () => {
        expect(moved(['a', 'b', 'c'], 0, 1)).toEqual(['b', 'a', 'c']);
        expect(moved(['a', 'b', 'c'], 2, 0)).toEqual(['c', 'a', 'b']);
        expect(moved(['a', 'b'], 0, -1)).toEqual(['a', 'b']);
        expect(moved(['a', 'b'], 1, 2)).toEqual(['a', 'b']);
    });
});

describe('the view of a map as the server takes it', () => {
    it('is what is on the screen', () => {
        expect(viewOf([10, 46, 17, 49])).toEqual([10, 46, 17, 49]);
    });

    it('brings a map that was moved around the world back', () => {
        expect(viewOf([370, 46, 377, 49])).toEqual([10, 46, 17, 49]);
        expect(viewOf([-350, 46, -343, 49])).toEqual([10, 46, 17, 49]);
    });

    it('keeps a view across the line of 180 degrees in one piece', () => {
        expect(viewOf([170, -20, 190, -10])).toEqual([170, -20, 190, -10]);
    });

    it('stays within the globe', () => {
        expect(viewOf([-300, -95, 300, 95])).toEqual([-180, -90, 180, 90]);
    });
});

describe('the layers of a vector file', () => {
    it('lists the ones that are switched off, each once', () => {
        expect(switched([], 'cities', false)).toEqual(['cities']);
        expect(switched(['cities'], 'cities', false)).toEqual(['cities']);
        expect(switched(['cities', 'borders'], 'cities', true)).toEqual(['borders']);
    });
});

it('gives a new photo the id that the server answers with', async () => {
    const section = { id: 's', text: '', view: null, shown: [], steps: {}, chart: null };
    const photo = { id: 'new-photo', image_id: 'image', description: '' };
    const send = vi.fn((content: Draft, revision: number) =>
        Promise.resolve<Answer>({
            kind: 'saved',
            revision: revision + 1,
            content: { ...content, sections: [{ ...section, photo: { ...photo, id: 'id-photo' } }] },
        }),
    );
    const saver = createSaver({ content: empty, revision: 0, send });
    saver.change((draft) => ({ ...draft, sections: [{ ...section, photo }] }));
    await vi.advanceTimersByTimeAsync(800);

    expect(saver.get().content.sections?.[0]?.photo?.id).toBe('id-photo');
    expect(saver.key('id-photo')).toBe('new-photo');
});

describe('a newer version of a dataset', () => {
    const offer = {
        from: 'old',
        source: source('new'),
        take: { version_id: 'new', style: null, variable: 0, step: 1, off: [] },
        steps: 2,
        left_out: [],
    };

    it('takes the place of the old one, and steps that the new file has no map for are dropped', () => {
        const layer = { ...layerFor(source('old')), id: 'a', title: 'Mine', opacity: 0.5 };
        const section = { id: 's', text: '', view: null, shown: ['a'], chart: null, photo: null };
        const draft: Draft = {
            ...empty,
            layers: [layer],
            sections: [
                { ...section, steps: { a: 1, b: 7 } },
                { ...section, steps: { a: 2 } },
            ],
        };

        const taken = takeVersion(draft, 'a', offer);

        expect(taken.layers).toEqual([{ ...layer, ...offer.take }]);
        expect(taken.sections!.map((one) => one.steps)).toEqual([{ a: 1, b: 7 }, {}]);
    });
});

describe('what an offer of a newer version is worked out from', () => {
    it('changes with what a layer reads, and not with its name or opacity', () => {
        const layer = layerFor(source('a'));
        const before = readingOf([layer]);

        expect(readingOf([{ ...layer, title: 'Mine', opacity: 0.2, shown: false }])).toBe(before);
        expect(readingOf([{ ...layer, step: 1 }])).not.toBe(before);
        expect(readingOf([{ ...layer, off: ['places'] }])).not.toBe(before);
    });
});
