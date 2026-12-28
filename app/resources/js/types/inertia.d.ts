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

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            /** Whether people can create an account without an invitation. */
            registration_open: boolean;
            /** How many changes of AI assistants the person has to decide about. */
            proposals_waiting: number;
            auth: { user: User | null };
            /** How many faults go on. Only administrators are told. */
            attention: number | null;
            status: string | null;
        };
    }
}
