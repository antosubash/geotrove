import { cx } from './cx';

export default function Spinner({ className }: { className?: string }) {
    return (
        <span
            aria-hidden="true"
            className={cx('size-4 animate-spin rounded-full border-2 border-current border-t-transparent', className)}
        />
    );
}
