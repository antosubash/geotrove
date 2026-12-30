import { type ClassNameValue, twMerge } from 'tailwind-merge';

/** Joins class names. A later one wins over an earlier one for the same thing, so a page can change a component. */
export function cx(...classes: ClassNameValue[]): string {
    return twMerge(...classes);
}
