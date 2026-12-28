import { Button, Text } from '@fluxui-dev/react';

import { t } from '@/lib/i18n';

interface Props {
    current: number;
    last: number;
    onPageChange: (page: number) => void;
    className?: string;
}

/** Ours, because the one of Flux has English words that nobody can change. */
export default function Pagination({ current, last, onPageChange, className = '' }: Props) {
    return (
        <nav
            aria-label={t('Pages of results')}
            className={`flex flex-wrap items-center justify-between gap-3 ${className}`}
        >
            <Button size="sm" disabled={current <= 1} onClick={() => onPageChange(current - 1)}>
                {t('Previous')}
            </Button>
            <Text>{t('Page :page of :last', { page: current, last })}</Text>
            <Button size="sm" disabled={current >= last} onClick={() => onPageChange(current + 1)}>
                {t('Next')}
            </Button>
        </nav>
    );
}
