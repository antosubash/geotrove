export type ProjectAccess = 'private' | 'shared' | 'public';

/** Who can open a project, in a word. */
export const accessNames: Record<ProjectAccess, string> = {
    private: 'Private',
    shared: 'Members',
    public: 'Public',
};
