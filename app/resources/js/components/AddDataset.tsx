/** Finds a dataset to put on a map, among those that the author may open. */

import { Button, Input, Text } from '@fluxui-dev/react';
import { useEffect, useState } from 'react';

import { t } from '@/lib/i18n';
import type { Source } from '@/lib/presentation';
import { useLatestReload } from '@/lib/use-latest-reload';

type AddDatasetProps = {
    choices?: Source[];
    onAdd: (source: Source) => void;
    /** The prop of the page that holds the choices. */
    prop?: 'choices' | 'table_choices';
    /** What the button that opens the list says. */
    label?: string;
};

export default function AddDataset({ choices, onAdd, prop = 'choices', label }: AddDatasetProps) {
    const [open, setOpen] = useState(false);
    const [words, setWords] = useState('');
    const reload = useLatestReload();

    // Asked for when the list opens, and again a moment after the author stops typing.
    useEffect(() => {
        if (!open) return;
        const timer = setTimeout(() => reload({ only: [prop], data: { q: words }, replace: true }), words ? 300 : 0);

        return () => clearTimeout(timer);
    }, [open, words]);

    if (!open) {
        return (
            <Button variant="primary" className="self-start" onClick={() => setOpen(true)}>
                {label ?? t('Add a dataset')}
            </Button>
        );
    }

    return (
        <div className="flex flex-col gap-3">
            <Input
                type="search"
                autoFocus
                label={t('Search for a dataset')}
                value={words}
                onChange={(event) => setWords(event.target.value)}
            />
            {choices && choices.length === 0 && <Text>{t('No dataset that you can open matches.')}</Text>}
            <ul className="flex flex-col gap-2" aria-label={t('Datasets to add')}>
                {choices?.map((choice) => (
                    <li key={choice.version_id} className="flex items-center gap-3">
                        <Text className="min-w-0 flex-1 wrap-anywhere">{choice.title}</Text>
                        <Button
                            size="sm"
                            aria-label={t('Add :title', { title: choice.title })}
                            onClick={() => {
                                onAdd(choice);
                                setOpen(false);
                                setWords('');
                            }}
                        >
                            {t('Add')}
                        </Button>
                    </li>
                ))}
            </ul>
            <Button variant="ghost" className="self-start" onClick={() => setOpen(false)}>
                {t('Cancel')}
            </Button>
        </div>
    );
}
