import type { AgreedAccess } from '@/lib/project';

export type Agreed = '' | AgreedAccess;

/** The dataset stays in a project that its owner cannot name, or may not put datasets into any more. */
export const STAYS = 'stays';

interface Now {
    /** The choice that leaves the project as it is: its id, `STAYS`, or empty for no project. */
    project: string;
    agreed: Agreed;
    /** The day on which it becomes public, as a date field has it. Empty for none. */
    date: string;
    /** Whether the owner may still open it further where it is. */
    mayOpenFurther: boolean;
}

const order: Agreed[] = ['', 'shared', 'internal', 'public'];

/** What the server lets the owner agree to for a choice of project. */
export function levels(project: string, now: Now): Agreed[] {
    if (project === '') {
        // One that leaves its project is held back first.
        return now.project === '' ? ['', 'internal', 'public'] : [''];
    }
    if (project === now.project && !now.mayOpenFurther) {
        return order.slice(0, order.indexOf(now.agreed) + 1);
    }

    return order;
}

/** Whether the dataset gets a day on which it becomes public. Closing it further makes the old one count as new. */
export function setsDate(project: string, agreed: Agreed, date: string, now: Now): boolean {
    return (
        date !== '' &&
        agreed !== 'public' &&
        (date !== now.date || project !== now.project || order.indexOf(agreed) < order.indexOf(now.agreed))
    );
}

/** The date to go on with after another level is chosen. Whoever closes the dataset further means its stored date too. */
export function dateAfter(project: string, agreed: Agreed, date: string, now: Now): string {
    const closes = project === now.project && order.indexOf(agreed) < order.indexOf(now.agreed);
    return closes && date === now.date ? '' : date;
}

/** Whether a date can be set for this choice. One that leaves its project is held back first. */
export function offersDate(project: string, agreed: Agreed, now: Now): boolean {
    return (
        agreed !== 'public' &&
        !(project === '' && now.project !== '') &&
        (now.mayOpenFurther || project !== now.project)
    );
}

/** Whether everyone can be let find the dataset for this choice. One that leaves its project is held back first. */
export function offersFinding(project: string, agreed: Agreed, isOn: boolean, now: Now): boolean {
    return (
        agreed !== 'public' &&
        !(project === '' && now.project !== '') &&
        // Whoever may not open it further can still switch it off.
        (now.mayOpenFurther || project !== now.project || isOn)
    );
}

/**
 * Whether the choice gives something to everyone that they do not get yet. Where someone has to review that, the owner
 * sends it to them. The server decides; this only tells the owner before they press the button.
 */
export function reachesEveryone(agreed: Agreed, date: string, onRequest: boolean, now: Now, wasOnRequest: boolean) {
    if (now.agreed === 'public') return false;

    const isSooner = date !== '' && (now.date === '' || date < now.date);
    return agreed === 'public' || isSooner || (onRequest && !wasOnRequest);
}

/** Whether a dataset that nobody has reviewed comes to everyone because it moves into a public project. */
export function entersPublic(project: string, isPublic: boolean, now: Now, wasInPublic: boolean): boolean {
    return now.project !== '' && project !== '' && project !== now.project && isPublic && !wasInPublic;
}

/** Whether the owner has to look at what opens and confirm it. */
export function needsConfirmation(project: string, agreed: Agreed, date: string, now: Now): boolean {
    if (setsDate(project, agreed, date, now)) {
        return true;
    }

    // The members of a project are few and known. Staff and everyone are not.
    return (
        order.indexOf(agreed) >= order.indexOf('internal') &&
        (project !== now.project || order.indexOf(agreed) > order.indexOf(now.agreed))
    );
}
