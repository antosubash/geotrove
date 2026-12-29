import { Callout, Heading, Switch, Text, Textarea } from '@fluxui-dev/react';

import type { Opening } from '@/components/WhatOpens';
import { t } from '@/lib/i18n';

interface Props {
    checked: boolean;
    onChange: (checked: boolean) => void;
    /** It was not on before, so the owner reads first what everyone learns. */
    isNew: boolean;
    /** The dataset is in a project that is not public. */
    isNarrowed: boolean;
    opening: Opening;
    /** What people have to accept who ask. */
    terms: string;
    onTerms: (terms: string) => void;
    termsError?: string;
    error?: string;
}

/** Lets the owner decide whether everyone finds the dataset who may not open it. */
export default function Offer({
    checked,
    onChange,
    isNew,
    isNarrowed,
    opening,
    terms,
    onTerms,
    termsError,
    error,
}: Props) {
    return (
        <div className="flex flex-col gap-4">
            <Switch
                label={t('Everyone may find it and ask for access')}
                description={
                    isNarrowed
                        ? t('As soon as the project is public. It opens nothing: you decide who gets access.')
                        : t(
                              'It is in the catalog, also for people without an account. It opens nothing: you decide who gets access.',
                          )
                }
                checked={checked}
                onCheckedChange={onChange}
            />
            {error && (
                <Text role="alert" className="text-red-600 dark:text-red-400">
                    {error}
                </Text>
            )}
            {checked && (
                <Textarea
                    label={t('Terms for those who ask')}
                    badge={t('Optional')}
                    description={t(
                        'Everyone can read them, and whoever asks has to accept them. A change counts for those who ask afterwards.',
                    )}
                    rows={4}
                    maxLength={5000}
                    value={terms}
                    onChange={(event) => onTerms(event.target.value)}
                    error={termsError}
                />
            )}
            {checked &&
                isNew &&
                (opening.blocked ? (
                    <Callout variant="warning" heading={t('Nobody can ask for it yet')} text={opening.blocked} />
                ) : (
                    <WhatEveryoneLearns opening={opening} />
                ))}
        </div>
    );
}

function WhatEveryoneLearns({ opening: { photos, versions } }: { opening: Opening }) {
    return (
        <div className="flex flex-col gap-4 rounded-lg border border-zinc-200 p-4 dark:border-zinc-700">
            <Heading level={2}>{t('What everyone will learn')}</Heading>
            <Text>
                {t(
                    'The title, the description, the licence, the keywords, the authors, the time covered, the source and your name.',
                )}{' '}
                {t('Check that none of these gives away what has to stay secret, such as a place.')}
            </Text>
            <Text>
                {photos
                    ? t('That it holds photos, but not how many, and no photo or place.')
                    : t(
                          'Whether it is a raster or a vector file, and the number, the date and the size of each released version:',
                      )}
            </Text>
            {versions.length > 0 && (
                <ul className="list-disc pl-5">
                    {versions.map((version) => (
                        <li key={version.id}>
                            <Text>
                                {version.withdrawn
                                    ? t('Version :number, withdrawn', { number: version.number })
                                    : t('Version :number, :size', { number: version.number, size: version.size })}
                            </Text>
                        </li>
                    ))}
                </ul>
            )}
            {!photos && (
                <Text>
                    {t(
                        'Nobody learns the names of files and columns, what you wrote about a version, or where the data lies.',
                    )}
                </Text>
            )}
        </div>
    );
}
