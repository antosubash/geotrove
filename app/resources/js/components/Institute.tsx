import { usePage } from '@inertiajs/react';

import type { InstituteBrand } from '@/types/inertia';
import { t } from '@/lib/i18n';

/** The institute's own logo and name, which stand beside those of Geotrove. Nothing if it has given neither. */
export default function Institute({ className = '' }: { className?: string }) {
    // An error page may lack any of the shared props.
    const { institute } = usePage().props as { institute?: InstituteBrand | null };
    if (!institute) {
        return null;
    }

    return (
        <div className={`flex min-w-0 flex-col gap-2 ${className}`}>
            <InstituteLogo institute={institute} className="max-h-12 max-w-full" />
            {institute.name && (
                <span className="text-sm text-balance wrap-anywhere text-zinc-600 dark:text-zinc-300">
                    {institute.name}
                </span>
            )}
        </div>
    );
}

/** The logo alone. In dark mode it gets a white ground, because a logo is often dark. */
export function InstituteLogo({ institute, className = '' }: { institute: InstituteBrand; className?: string }) {
    if (!institute.logo) {
        return null;
    }
    const { url, width, height } = institute.logo;

    return (
        <img
            src={url}
            width={width}
            height={height}
            // Beside the name it would be said twice.
            alt={institute.name ? '' : t("The institute's logo")}
            className={`h-auto w-auto rounded-sm object-contain dark:bg-white dark:p-1 ${className}`}
        />
    );
}
