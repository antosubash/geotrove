/** How often datasets were used, as `services/usage.rs` counts it. */
export interface Ways {
    browser: number;
    script: number;
    assistant: number;
}

export interface Month {
    /** Such as `2026-12`. */
    month: string;
    opens: Ways;
    downloads: Ways;
}

/** What the page of one dataset says. Nothing for those who may not know. */
export type Totals = {
    opens: number;
    downloads: number;
    /** Whether this person may also see each month. */
    by_month: boolean;
} | null;
