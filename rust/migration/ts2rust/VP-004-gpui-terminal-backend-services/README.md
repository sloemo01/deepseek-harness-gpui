# TypeScript-to-Rust migration bundle

Generated with schema `dsh-ts2rust-bundle-v2` from two TypeScript source files:

- `packages/client/ui-conversation/src/client/skeleton/ConversationSession.tsx`
- `packages/client/ui-sidebar-terminal/src/client/index.ts`

Authoritative extraction artifacts retained here:

- `ts2rust-ir.json`: schema-versioned extraction IR.
- `components.generated.jsxmap`: deterministic JSX tree/props/expression map.
- `fixtures.generated.json`: generated fixture inventory.
- `skeleton-index.json`: inventory and coverage checklist.
- `type-conversion-notes.json`: explicit lossy conversion notes.

The provisional `types.generated.rs` and `functions.generated.rs` todo skeletons were intentionally removed after extraction review; they are not production implementation and must not be committed as such.

Wave-2 runtime evidence is in `wave2-runtime-evidence.json`, with screenshots and exact Host logs beside it. The dynamic runs reproduce the externally owned desktop composition failure rather than hiding it behind GPUI presentation changes.
