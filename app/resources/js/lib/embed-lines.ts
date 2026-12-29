/** The frame that shows a map on another website. */
export function embedLines(address: string, title: string, height: string): string {
    const text = (value: string) =>
        value.replace(/[&<>"]/g, (sign) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[sign]!);

    // `allowfullscreen`, or the button for it on the map does nothing.
    return `<iframe src="${text(address)}" title="${text(title)}" width="100%" height="${height}" style="border: 0" loading="lazy" allowfullscreen></iframe>`;
}
