/** What the editors of maps, stories and dashboards all show around their own parts. */

import { Button, Callout, Input, Text, Textarea } from '@/components/ui';

import { t } from '@/lib/i18n';
import type { Saving } from '@/lib/map-draft';

/** Says that the draft was changed elsewhere, and loads it again. */
export function DraftChanged({ state, stopAsking }: { state: Saving['state']; stopAsking: () => void }) {
    if (state !== 'changed') return null;

    return (
        <Callout
            variant="danger"
            role="alert"
            actions={
                <Button
                    onClick={() => {
                        stopAsking();
                        window.location.reload();
                    }}
                >
                    {t('Load it again')}
                </Button>
            }
        >
            <Text>
                {t('This draft has been changed elsewhere since you opened it. Load it again before you go on.')}
            </Text>
        </Callout>
    );
}

/** The title, and the text that goes above the rest. */
export function DraftTexts({
    title,
    summary,
    description,
    onChange,
}: {
    title: string;
    summary: string;
    /** Says where readers see the text. */
    description: string;
    onChange: (change: { title: string } | { summary: string }) => void;
}) {
    return (
        <>
            <Input
                label={t('Title')}
                value={title}
                maxLength={255}
                required
                onChange={(event) => onChange({ title: event.target.value })}
            />
            <Textarea
                label={t('Text')}
                description={description}
                rows={4}
                maxLength={10000}
                value={summary}
                onChange={(event) => onChange({ summary: event.target.value })}
            />
        </>
    );
}

/** At the foot of the screen, wherever in the editor the author is. */
export function DraftStatus({ state, errors }: { state: Saving['state']; errors: string[] }) {
    return (
        <div className="sticky bottom-0 z-10 flex flex-col gap-2 bg-white py-2 dark:bg-zinc-800">
            {errors.length > 0 && (
                <Callout variant="warning" role="alert">
                    {errors.map((error) => (
                        <Text key={error}>{error}</Text>
                    ))}
                </Callout>
            )}
            <Text role="status">
                {state === 'saved' && t('All changes are saved.')}
                {state === 'saving' && t('Saving…')}
                {state === 'retrying' && t('Not saved yet. Trying again.')}
                {(state === 'refused' || state === 'changed') && t('Not saved.')}
            </Text>
        </div>
    );
}
