import { msg } from '@/lib/i18n';

export type ProjectAccess = 'private' | 'shared' | 'internal' | 'public';

/** Since when everyone can find a dataset that they have to ask for. */
export type Offered = 'now' | 'once_project_is_public';

/** What the owner of a dataset has agreed to. */
export type AgreedAccess = 'shared' | 'internal' | 'public';

/** Who can open a project, in a word. Pages translate it with `t`. */
export const accessNames: Record<ProjectAccess, string> = {
    private: msg('Private'),
    shared: msg('Members'),
    internal: msg('Staff'),
    public: msg('Public'),
};
