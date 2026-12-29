import '@inertiajs/core';

export interface User {
    id: number;
    name: string;
    email: string;
    email_verified_at: string | null;
    is_admin: boolean;
    created_at: string;
    updated_at: string;
}

/** The institute that runs this system, as it shows itself beside Geotrove. */
export interface InstituteBrand {
    name: string | null;
    logo: { url: string; width: number; height: number } | null;
}

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            /** The language of this page, such as `de`. */
            locale: string;
            /** Nothing if it has given neither a name nor a logo. */
            institute: InstituteBrand | null;
            /** Whether people can create an account without an invitation. */
            registration_open: boolean;
            /** How many changes of AI assistants the person has to decide about. */
            proposals_waiting: number;
            /** How many reports about photos the person has to decide about. */
            reports_waiting: number;
            /** How many requests for access the person has to answer. */
            requests_waiting: number;
            /** How many datasets the person has to review. */
            reviews_waiting: number;
            auth: { user: User | null };
            /** How many faults go on. Only administrators are told. */
            attention: number | null;
            status: string | null;
        };
    }
}
