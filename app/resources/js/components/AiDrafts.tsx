import { Button, Callout, Heading, Text } from '@fluxui-dev/react';
import { useEffect, useRef, useState } from 'react';

import { askForDraft, type Offer, type Texts } from '@/lib/drafts';
import { t } from '@/lib/i18n';

interface Props {
    datasetId: string;
    offer: Offer;
    isCollection: boolean;
    onDraft: (draft: Texts) => void;
}

/** Offers drafts of the title, the description and the keywords, and says before what is sent to whom. */
export default function AiDrafts({ datasetId, offer, isCollection, onDraft }: Props) {
    const [isAsking, setIsAsking] = useState(false);
    const [isDone, setIsDone] = useState(false);
    const [problem, setProblem] = useState('');
    const asking = useRef<AbortController>(undefined);

    useEffect(() => () => asking.current?.abort(), []);

    async function ask() {
        const { signal } = (asking.current = new AbortController());
        setIsAsking(true);
        setIsDone(false);
        setProblem('');
        try {
            const draft = await askForDraft(datasetId, signal);
            if (signal.aborted) return;
            onDraft(draft);
            setIsDone(true);
        } catch (error) {
            if (signal.aborted) return;
            setProblem((error as Error).message);
        }
        setIsAsking(false);
    }

    return (
        <section className="mt-6 flex flex-col gap-3 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{t('Drafts by AI')}</Heading>
            <Text className="wrap-anywhere">
                {offer.is_in_house
                    ? t(
                          'A language model on the server :name of your institute can draft the title, the description and the keywords.',
                          { name: offer.to },
                      )
                    : t(
                          'A language model of :name can draft the title, the description and the keywords. What is sent leaves the institute.',
                          { name: offer.to },
                      )}
            </Text>
            <Text>
                {isCollection
                    ? t(
                          'Sent are the saved title, description, keywords and time covered. No photos, places, file names or people are sent.',
                      )
                    : t(
                          'Sent are the saved title, description, keywords and time covered, and from the file its kind, the names of layers, columns and variables with their units and times, the coordinate system and the extent. No rows, values, file names or people are sent.',
                      )}
            </Text>
            {offer.is_allowed ? (
                <Button className="self-start max-sm:w-full" loading={isAsking} disabled={isAsking} onClick={ask}>
                    {t('Draft with AI')}
                </Button>
            ) : (
                <Text variant="strong">
                    {isCollection
                        ? t('This works only once everyone can open the collection.')
                        : t(
                              'This works only once the owner has switched on “AI assistants may read this” on the page of the dataset, or everyone can open it.',
                          )}
                </Text>
            )}
            <div role="status">
                {isAsking && <Text>{t('This can take up to a minute.')}</Text>}
                {isDone && (
                    <Text>
                        {t(
                            'The drafts are below their fields. Check them: a model can be wrong. Nothing is stored until you save.',
                        )}
                    </Text>
                )}
            </div>
            {problem && (
                <div role="alert">
                    <Callout variant="danger" heading={problem} />
                </div>
            )}
        </section>
    );
}
