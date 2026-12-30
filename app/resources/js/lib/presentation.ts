import type { MapLayer, MapVersion } from '@/lib/dataset-map';
import { msg } from '@/lib/i18n';
import { mapAt } from '@/lib/series';
import type { Style } from '@/lib/style';

export type PresentationKind = 'map' | 'story' | 'dashboard';

/** Pages translate them with `t`. */
export const kindNames: Record<PresentationKind, string> = {
    map: msg('Map'),
    story: msg('Story'),
    dashboard: msg('Dashboard'),
};

/** One entry of a list of maps, stories and dashboards. */
export interface PresentationEntry {
    id: string;
    kind: PresentationKind;
    title: string;
    summary: string;
    /** The address of a small picture of its top layer, if it has one. */
    picture: string | null;
}

/** A layer as a content holds it. */
export interface ContentLayer {
    id: string;
    version_id: string;
    title: string | null;
    style: Style | null;
    opacity: number;
    shown: boolean;
    variable: number;
    step: number;
    off: string[];
}

/** A dataset behind a content. */
export interface Source {
    version_id: string;
    dataset_id: string;
    title: string;
    number: number;
    licence: string;
}

/**
 * The layers of a content as the map draws them, from bottom to top: in the colours and at the time that the content
 * says, and else as the dataset has them. A layer without a map is left out.
 */
export function mapLayers(layers: ContentLayer[], maps: Record<string, MapVersion>, sources: Source[]): MapLayer[] {
    return layers.flatMap(({ id, version_id, title, style, opacity, shown, variable, step, off }) => {
        const map = maps[version_id];
        if (!map) return [];
        const version = mapAt({ ...map, style: style ?? map.style }, { variable, step });
        const name = title || sources.find((source) => source.version_id === version_id)?.title || '';

        // A file with one layer has no box for it, so it cannot be switched off.
        return [{ id, version, title: name, opacity, shown, off: map.layers?.length > 1 ? off : [] }];
    });
}

/** A dataset in a draft, or photos of one collection, as its author is told about it before publishing. */
export interface Used {
    /** What the author called the layers and charts from it. */
    titles: string[];
    /** Nothing if the author may not open it any more. */
    dataset: { id: string; title: string; number: number } | null;
    /** Withdrawn or not released; a photo also if it is hidden or not checked again. */
    is_held_back: boolean;
    is_photo?: boolean;
    /** The licence of the photos does not let everyone have them. */
    is_licence_closed?: boolean;
}

/** Why readers do not get this part. */
export function whyMissing({ dataset, is_held_back, is_photo, is_licence_closed }: Used): string {
    if (is_photo) {
        if (!dataset) {
            return msg('You cannot open a photo any more, or it is gone.');
        }
        if (is_held_back) {
            return msg('A photo is withheld, reported or not checked again.');
        }

        return is_licence_closed
            ? msg('The licence of a photo does not let everyone use it.')
            : msg('Not everyone who can open the project can open the photos of this collection.');
    }
    if (!dataset) {
        return msg('You cannot open this dataset any more, or it is gone.');
    }

    return is_held_back
        ? msg('This version is withdrawn or not released yet.')
        : msg('Not everyone who can open the project can open this dataset.');
}

/** A photo of a section, as the draft and what is published hold it. */
export interface PhotoPart {
    id: string;
    image_id: string;
    /** What is in it, for those who cannot see it. */
    description: string;
}

/** What a page says under a photo, as the collection has it now. */
export interface PhotoAbout {
    licence: string | null;
    credit: string | null;
    /** Withheld, reported or not checked again, so readers do not get it. Always false for readers. */
    is_hidden: boolean;
}
