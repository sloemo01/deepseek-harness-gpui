# TypeScript-to-Rust migration bundle

Pre-integration evidence generated from `8` TypeScript source file(s) before the `57a22bc1c9` integrated head. It is used only as a TS2RUST JSX-IR pipeline sample, not as current production implementation evidence.

- `types.generated.rs`: mechanically translated interfaces/enums/type aliases; review variance, nullability, branded types, and exact serde representation before use.
- `functions.generated.rs`: exact function signatures with `todo!` bodies; translate bodies from the IR, not from memory.
- `components.generated.jsxmap`: deterministic JSX tree/props map for GPUI reconstruction.
- `skeleton-index.json`: inventory and coverage checklist.

Do not commit these generated files blindly as implementation. Use them as the mechanical starting point, then validate against TypeScript tests/oracles.
