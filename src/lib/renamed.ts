/** What the file of a diff was called before, when it was renamed there. */
export const renamedFrom = (diff: string): string | null => /^rename from (.+)$/m.exec(diff)?.[1] ?? null;
