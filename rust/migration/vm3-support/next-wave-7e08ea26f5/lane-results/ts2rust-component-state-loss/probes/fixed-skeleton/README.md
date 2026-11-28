# TypeScript-to-Rust migration bundle

Generated from `6` TypeScript source file(s).

- `types.generated.rs`: mechanically translated interfaces/enums/type aliases; review variance, nullability, branded types, and exact serde representation before use.
- `functions.generated.rs`: function, arrow-function, and class-method signatures with `todo!` bodies; translate bodies from the IR, not from memory. Behavior comments are loss prevention cues, not implementations.
- `components.generated.jsxmap`: schema-versioned deterministic JSX tree/props/expression map for GPUI or Leptos reconstruction, including event/ref/controlled-attribute roles and child-component boundaries.
- `component-behavior.generated.json`: schema-versioned component ownership for hooks, refs, effect dependencies/cleanup, timers, subscriptions, focus/scroll operations, nested/factory-produced component boundaries, and per-component JSX summaries.
- `skeleton-index.json`: inventory and coverage checklist.
- `type-conversion-notes.json`: explicit lossy conversion notes. Unknown types intentionally fall back to `serde_json::Value` rather than fabricated identifiers.

Do not commit these generated files blindly as implementation. Use them as the mechanical starting point, then validate against TypeScript tests/oracles.
