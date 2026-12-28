import { parts } from '@/lib/hidden';
import { t } from '@/lib/i18n';

/** A text with a mark for each character in it that a page would not show. For texts that someone has to judge. */
export default function Plain({ children }: { children: string }) {
    return (
        <span className="wrap-anywhere whitespace-pre-wrap">
            {parts(children).map(({ text, isHidden }, index) =>
                isHidden ? (
                    <mark
                        key={index}
                        title={t('Characters that are not visible')}
                        className="mx-0.5 rounded bg-amber-200 px-1 font-mono text-xs text-amber-950"
                    >
                        {text}
                    </mark>
                ) : (
                    text
                ),
            )}
        </span>
    );
}
