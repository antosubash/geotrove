export type Agreed = '' | 'shared' | 'public';

/** The dataset stays in a project that its owner cannot name, or may not put datasets into any more. */
export const STAYS = 'stays';

interface Now {
    /** The choice that leaves the project as it is: its id, `STAYS`, or empty for no project. */
    project: string;
    agreed: Agreed;
    /** Whether the owner may still open it further where it is. */
    mayOpenFurther: boolean;
}

const order: Agreed[] = ['', 'shared', 'public'];

/** What the server lets the owner agree to for a choice of project. */
export function levels(project: string, now: Now): Agreed[] {
    if (project === '') {
        // One that leaves its project is held back first.
        return now.project === '' ? ['', 'public'] : [''];
    }
    if (project === now.project && !now.mayOpenFurther) {
        return order.slice(0, order.indexOf(now.agreed) + 1);
    }

    return order;
}

/** Whether the owner has to look at what opens and confirm it. */
export function needsConfirmation(project: string, agreed: Agreed, now: Now): boolean {
    return agreed === 'public' && (project !== now.project || now.agreed !== 'public');
}
