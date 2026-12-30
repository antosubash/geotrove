import { Separator as BaseSeparator } from '@base-ui/react/separator';

import { cx } from './cx';

export default function Separator({ text, className }: { text?: string; className?: string }) {
    const line = 'h-px grow border-0 bg-zinc-800/15 dark:bg-white/20';

    if (!text) {
        return <BaseSeparator className={cx(line, 'w-full grow-0', className)} />;
    }

    return (
        <div className={cx('flex w-full items-center gap-6', className)}>
            <BaseSeparator className={line} />
            <span className="text-sm font-medium text-zinc-500 dark:text-white/70">{text}</span>
            <BaseSeparator className={line} />
        </div>
    );
}
