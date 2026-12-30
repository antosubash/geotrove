/** A photo of a story, with what its licence asks to be said under it. */

import { Text } from '@fluxui-dev/react';
import { useState } from 'react';

import { t } from '@/lib/i18n';
import { licenceName } from '@/lib/licence';
import type { PhotoAbout, PhotoPart } from '@/lib/presentation';
import { photoAddress } from '@/lib/reader-requests';

type StoryPhotoProps = {
    photo: PhotoPart;
    /** Missing for a photo that was chosen since the page came. */
    about?: PhotoAbout;
    size?: 'small' | 'medium';
};

export default function StoryPhoto({ photo, about, size = 'medium' }: StoryPhotoProps) {
    const [isGone, setIsGone] = useState(false);

    if (isGone) {
        return <Text>{t('This photo cannot be shown.')}</Text>;
    }

    return (
        <figure className="flex min-w-0 flex-col gap-2">
            <img
                // The address that the page of the collection uses, so that each reader is asked about again.
                src={photoAddress(photo.image_id, size)}
                alt={photo.description || t('A photo without a description')}
                loading="lazy"
                onError={() => setIsGone(true)}
                className={`max-w-full self-start rounded-lg object-contain ${size === 'small' ? 'max-h-48' : 'max-h-[40dvh] lg:max-h-[70dvh]'}`}
            />
            {about && (
                <figcaption className="text-sm wrap-anywhere text-zinc-600 dark:text-zinc-400">
                    {[about.credit, about.licence ? licenceName(about.licence) : t('Licence unknown')]
                        .filter(Boolean)
                        .join(' · ')}
                </figcaption>
            )}
        </figure>
    );
}
