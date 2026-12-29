/** Finds a photo for a section, in the collections that the author may open. */

import { Button, Input, Text } from '@fluxui-dev/react';
import { useEffect, useState } from 'react';

import { t } from '@/lib/i18n';
import { useLatestReload } from '@/lib/use-latest-reload';

export interface Collection {
    id: string;
    title: string;
}

/** One page of the photos of a collection that others can get. */
export interface PhotoChoices {
    collection: string;
    per_page: number;
    data: { id: string }[];
    current_page: number;
    last_page: number;
}

type PhotoChooserProps = {
    collections?: Collection[];
    choices?: PhotoChoices | null;
    onChoose: (image: string) => void;
};

export default function PhotoChooser({ collections, choices: loaded, onChoose }: PhotoChooserProps) {
    const [open, setOpen] = useState(false);
    const [words, setWords] = useState('');
    const [collection, setCollection] = useState<Collection>();
    const [page, setPage] = useState(1);
    const reload = useLatestReload();
    // Not those of the collection that was looked at before.
    const choices = loaded?.collection === collection?.id ? loaded : undefined;

    // As with datasets: asked for when the list opens, and again a moment after the author stops typing.
    useEffect(() => {
        if (!open || collection) return;
        const timer = setTimeout(
            () => reload({ only: ['collections'], data: { q: words }, replace: true }),
            words ? 300 : 0,
        );

        return () => clearTimeout(timer);
    }, [open, words, collection]);

    useEffect(() => {
        if (!open || !collection) return;
        reload({ only: ['photo_choices'], data: { collection: collection.id, page }, replace: true });
    }, [open, collection?.id, page]);

    const close = () => {
        setOpen(false);
        setCollection(undefined);
    };

    if (!open) {
        return (
            <Button className="self-start" onClick={() => setOpen(true)}>
                {t('Add a photo')}
            </Button>
        );
    }

    return (
        <div className="flex min-w-0 flex-col gap-3">
            {!collection ? (
                <>
                    <Input
                        type="search"
                        autoFocus
                        label={t('Search for a collection of photos')}
                        value={words}
                        onChange={(event) => setWords(event.target.value)}
                    />
                    {collections && collections.length === 0 && (
                        <Text>{t('No collection of photos that you can open matches.')}</Text>
                    )}
                    <ul className="flex flex-col gap-2" aria-label={t('Collections of photos')}>
                        {collections?.map((one) => (
                            <li key={one.id}>
                                <Button
                                    size="sm"
                                    className="max-w-full"
                                    onClick={() => {
                                        setCollection(one);
                                        setPage(1);
                                    }}
                                >
                                    <span className="truncate">{one.title}</span>
                                </Button>
                            </li>
                        ))}
                    </ul>
                </>
            ) : (
                <>
                    <Text className="wrap-anywhere">{collection.title}</Text>
                    {choices && choices.data.length === 0 && (
                        <Text>{t('No photo here is checked and free to show.')}</Text>
                    )}
                    <ul className="grid grid-cols-3 gap-2 sm:grid-cols-4" aria-label={t('Photos to add')}>
                        {choices?.data.map((image, index) => (
                            <li key={image.id}>
                                <button
                                    type="button"
                                    className="block w-full cursor-pointer overflow-hidden rounded-lg focus-visible:outline-2"
                                    aria-label={t('Choose photo :number', {
                                        number: (choices.current_page - 1) * choices.per_page + index + 1,
                                    })}
                                    onClick={() => {
                                        onChoose(image.id);
                                        close();
                                    }}
                                >
                                    <img
                                        src={`/images/${image.id}/small`}
                                        alt=""
                                        loading="lazy"
                                        className="aspect-square w-full object-cover"
                                    />
                                </button>
                            </li>
                        ))}
                    </ul>
                    {choices && choices.last_page > 1 && (
                        <div className="flex flex-wrap gap-3">
                            <Button size="sm" disabled={page <= 1} onClick={() => setPage(page - 1)}>
                                {t('Previous')}
                            </Button>
                            <Button size="sm" disabled={page >= choices.last_page} onClick={() => setPage(page + 1)}>
                                {t('Next')}
                            </Button>
                        </div>
                    )}
                    <Button variant="ghost" className="self-start" onClick={() => setCollection(undefined)}>
                        {t('Another collection')}
                    </Button>
                </>
            )}
            <Button variant="ghost" className="self-start" onClick={close}>
                {t('Cancel')}
            </Button>
        </div>
    );
}
