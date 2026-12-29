import { Button, Callout, Input, Text } from '@fluxui-dev/react';
import { SparklesIcon } from '@fluxui-dev/react/icons';
import { router, usePage } from '@inertiajs/react';
import { type FormEvent, useEffect, useRef, useState } from 'react';

import { askCatalog, type Provider } from '@/lib/asking';
import { msg, t } from '@/lib/i18n';

/** What the page calls the filters, by the names that the server uses. */
const FILTERS: Record<string, string> = {
    q: msg('Search for words'),
    bbox: msg('Map area'),
    from: msg('Data from'),
    to: msg('Data to'),
    kind: msg('Type'),
    keyword: msg('Keyword'),
    licence: msg('Licence'),
    sort: msg('Order'),
};

/** A field for a question in plain words, which opens the catalog with the filters that answer it. */
export default function CatalogQuestion({ asked, onAnswer }: { asked: Provider; onAnswer: () => void }) {
    const { url } = usePage();
    const [question, setQuestion] = useState('');
    const [isAsking, setIsAsking] = useState(false);
    const [problem, setProblem] = useState('');
    // Said only on the address that the answer led to.
    const [leftOut, setLeftOut] = useState<{ url: string; names: string[] }>();
    const asking = useRef<AbortController>(undefined);

    useEffect(() => () => asking.current?.abort(), []);

    async function ask(event: FormEvent) {
        event.preventDefault();
        if (isAsking || question.trim() === '') return;
        const { signal } = (asking.current = new AbortController());
        setIsAsking(true);
        setProblem('');
        setLeftOut(undefined);
        try {
            const found = await askCatalog(question, signal);
            if (signal.aborted) return;
            router.get('/catalog', found.filters, {
                preserveState: true,
                onSuccess: (page) => {
                    setLeftOut({ url: page.url, names: found.left_out });
                    onAnswer();
                },
            });
        } catch (error) {
            if (signal.aborted) return;
            setProblem((error as Error).message);
        }
        setIsAsking(false);
    }

    return (
        <form onSubmit={ask} className="mt-6 flex flex-col gap-2">
            <div className="flex flex-col gap-3 sm:flex-row">
                <div className="grow">
                    <Input
                        aria-label={t('Ask a question')}
                        placeholder={t('Ask a question, such as “rasters about rain since 2015”')}
                        value={question}
                        onChange={(event) => setQuestion(event.target.value)}
                        maxLength={500}
                    />
                </div>
                <Button type="submit" icon={SparklesIcon} loading={isAsking} disabled={isAsking}>
                    {t('Ask')}
                </Button>
            </div>
            <Text className="wrap-anywhere">
                {asked.is_in_house
                    ? t(
                          'A language model on the server :name of your institute sets the filters. It gets your question, the types of data and the date of today.',
                          { name: asked.to },
                      )
                    : t(
                          'A language model of :name sets the filters. It gets your question, the types of data and the date of today, which leave the institute.',
                          { name: asked.to },
                      )}
            </Text>
            <div role="status">
                {isAsking && <Text>{t('This can take up to a minute.')}</Text>}
                {leftOut?.url === url && leftOut.names.length > 0 && (
                    <Text variant="strong">
                        {t('Left out, because the answer did not fit: :filters', {
                            filters: leftOut.names.map((name) => t(FILTERS[name] ?? name)).join(', '),
                        })}
                    </Text>
                )}
            </div>
            {problem && (
                <div role="alert">
                    <Callout variant="danger" heading={problem} />
                </div>
            )}
        </form>
    );
}
