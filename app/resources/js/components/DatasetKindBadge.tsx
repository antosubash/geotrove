import { Badge } from '@/components/ui';

import { msg, t } from '@/lib/i18n';

export type DatasetKind = 'raster' | 'vector' | 'images' | 'table';

const META: Record<DatasetKind, { label: string; color: 'emerald' | 'blue' | 'amber' | 'zinc'; darkClass: string }> = {
    raster: {
        label: msg('Raster'),
        color: 'emerald',
        darkClass: 'dark:bg-emerald-950/80 dark:text-emerald-100',
    },
    vector: {
        label: msg('Vector'),
        color: 'blue',
        darkClass: 'dark:bg-blue-950/80 dark:text-blue-100',
    },
    images: {
        label: msg('Photos'),
        color: 'amber',
        darkClass: 'dark:bg-amber-950/80 dark:text-amber-100',
    },
    table: {
        label: msg('Table'),
        color: 'zinc',
        darkClass: 'dark:bg-zinc-800 dark:text-zinc-100',
    },
};

export default function DatasetKindBadge({ kind }: { kind: DatasetKind }) {
    const { label, color, darkClass } = META[kind];

    return (
        <Badge size="sm" color={color} className={`inline-flex items-center gap-1 ${darkClass}`}>
            <KindIcon kind={kind} className="size-3" />
            <span>{t(label)}</span>
        </Badge>
    );
}

/** The sign of a type. It says nothing by itself, so the type stands beside it in words. */
export function KindIcon({ kind, className = '' }: { kind: DatasetKind; className?: string }) {
    if (kind === 'raster') {
        return (
            <svg aria-hidden="true" viewBox="0 0 16 16" fill="currentColor" className={`shrink-0 ${className}`}>
                <rect x="2" y="2" width="5" height="5" rx="0.75" opacity="0.9" />
                <rect x="9" y="2" width="5" height="5" rx="0.75" opacity="0.45" />
                <rect x="2" y="9" width="5" height="5" rx="0.75" opacity="0.45" />
                <rect x="9" y="9" width="5" height="5" rx="0.75" opacity="0.9" />
            </svg>
        );
    }

    if (kind === 'vector') {
        return (
            <svg
                aria-hidden="true"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
                className={`shrink-0 ${className}`}
            >
                <path d="M3.5 11.5 6.5 4.5 12.5 6.5 10.5 12.5Z" strokeLinejoin="round" />
                <circle cx="3.5" cy="11.5" r="1.2" fill="currentColor" stroke="none" />
                <circle cx="6.5" cy="4.5" r="1.2" fill="currentColor" stroke="none" />
                <circle cx="12.5" cy="6.5" r="1.2" fill="currentColor" stroke="none" />
                <circle cx="10.5" cy="12.5" r="1.2" fill="currentColor" stroke="none" />
            </svg>
        );
    }

    if (kind === 'table') {
        return (
            <svg
                aria-hidden="true"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
                className={`shrink-0 ${className}`}
            >
                <rect x="2" y="3" width="12" height="10" rx="1.5" />
                <path d="M2 6.5h12M7 6.5V13" />
            </svg>
        );
    }

    return (
        <svg
            aria-hidden="true"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
            className={`shrink-0 ${className}`}
        >
            <rect x="2" y="3.5" width="12" height="9" rx="1.5" />
            <circle cx="5.5" cy="6.5" r="1" fill="currentColor" stroke="none" />
            <path d="m3.5 11 3-3 2 2 2-2.5 2 3.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
    );
}
