// Must remain TypeScript, not TSX: string literals containing markup must not change ScriptKind.
export const clipped = '<response clipped></response>'
export const serialized = async <T>(operation: () => Promise<T>): Promise<T> => operation()
