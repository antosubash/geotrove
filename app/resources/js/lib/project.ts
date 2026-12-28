export type ProjectAccess = 'private' | 'shared' | 'internal' | 'public';

/** What the owner of a dataset has agreed to. */
export type AgreedAccess = 'shared' | 'internal' | 'public';

/** Who can open a project, in a word. */
export const accessNames: Record<ProjectAccess, string> = {
    private: 'Private',
    shared: 'Members',
    internal: 'Staff',
    public: 'Public',
};
