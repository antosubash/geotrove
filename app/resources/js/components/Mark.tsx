/** The Geotrove mark: a G of map cells, with one gold cell. docs/brand.md says how to use it. */
export default function Mark({ className }: { className?: string }) {
    return (
        <svg viewBox="0 0 16 16" className={className} aria-hidden="true">
            <path className="fill-ink dark:fill-paper" d="M0 0h16v4H4v8h8v-4h4v8H0z" />
            <path className="fill-gold" d="M8 8h4v4H8z" />
        </svg>
    );
}
