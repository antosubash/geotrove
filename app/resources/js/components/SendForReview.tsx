import { Callout, Text, Textarea } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';

interface Props {
    /** The group that reviews. */
    group: string;
    /** What they look at. */
    what?: 'dataset' | 'collection' | 'draft';
    error?: string;
    noteError?: string;
}

type Note = { name: string } | { value: string; onChange: (note: string) => void };

/** Tells the owner or author who looks at it before everyone gets it and what these people see. */
export default function SendForReview({ group, what = 'dataset', error, noteError, ...note }: Props & Note) {
    const field =
        'name' in note
            ? note
            : {
                  value: note.value,
                  onChange: (event: { target: { value: string } }) => note.onChange(event.target.value),
              };

    return (
        <div className="flex flex-col gap-4">
            <Callout heading={t('Someone from “:group” looks at this first', { group })}>
                <Text>{t('Nothing changes until one of them approves. Then it happens at once.')}</Text>
                <Text>
                    {what === 'draft'
                        ? t(
                              'Until then, everyone in this group can read the draft with your name and your note, without what guests may not open. If you change the draft, that ends and you have to send it again.',
                          )
                        : what === 'collection'
                          ? t(
                                'Until then, everyone in this group can see the collection with your name, the checked photos and your note.',
                            )
                          : t(
                                'Until then, everyone in this group can see and download the dataset, also versions that you have withdrawn, with your name and your note.',
                            )}
                </Text>
            </Callout>
            {error && (
                <Text role="alert" className="text-red-600 dark:text-red-400">
                    {error}
                </Text>
            )}
            <Textarea
                label={t('Note for the reviewers')}
                badge={t('Optional')}
                description={
                    what === 'draft' ? undefined : t('Such as where the data comes from, and why everyone may have it.')
                }
                rows={3}
                maxLength={1000}
                error={noteError}
                {...field}
            />
        </div>
    );
}
