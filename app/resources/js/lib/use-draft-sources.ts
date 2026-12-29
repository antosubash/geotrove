/** The datasets of a draft, also those that were added since its page came. */

import { useEffect, useState } from 'react';

import type { Saving } from '@/lib/map-draft';
import type { Source } from '@/lib/presentation';
import { useLatestReload } from '@/lib/use-latest-reload';

/**
 * `missing` are the versions for which the page has not got what it needs from the props in `only` yet. They are asked
 * for again after each save while one is missing, so that a lost request or a removed and added part comes back.
 */
export function useDraftSources(sources: Source[], state: Saving['state'], missing: string[], only: string[]) {
    const [added, setAdded] = useState<Source[]>([]);
    const reload = useLatestReload();
    useEffect(() => {
        if (state === 'saved' && missing.length > 0) reload({ only });
    }, [state, missing.join()]);

    return {
        known: [...sources, ...added.filter((one) => !sources.some((s) => s.version_id === one.version_id))],
        add: (source: Source) => setAdded((all) => [...all, source]),
    };
}
