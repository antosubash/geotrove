/** Puts a text on the clipboard, and tells whether it got there. */
export async function copyText(text: string): Promise<boolean> {
    try {
        // Browsers give no clipboard to a page served without TLS, and may refuse one that has it.
        await navigator.clipboard.writeText(text);
        return true;
    } catch {
        return false;
    }
}
