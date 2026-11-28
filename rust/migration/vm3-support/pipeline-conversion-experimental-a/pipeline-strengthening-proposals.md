# Pipeline strengthening proposals — lane `experimental-a`

Validation-only proposals; `rust/tools` was not edited. Counts come from `conversion-quality.json` for rewrite baseline `4e26708c6bbcd74823115e1e50aa333a6556a00e`.

## P0 — make the current IR lossless where it is already deterministic

1. **Normalize variable-statement kinds and render variable declarations.** `ts.SyntaxKind` reverse lookup emits `FirstStatement` for this lane while `ts2rust-skeleton.mjs:99-106` expects `VariableStatement`; 739 variable declarations, including runtime zod schemas and function-valued constants, currently produce no skeleton. Acceptance: every variable declaration appears in `skeleton-index.json` with name, type, initializer reference, export status and a constant/function/schema classification.
2. **Extract decorators structurally.** Capture expression text and arguments for the 76 observed `@Remote` lines, at class/member/parameter positions. Acceptance: `packages/experimental/api-speech-to-text/src/index.ts:53` yields structured `{ decorator: 'Remote', arguments: { mode: 'stream' } }` or equivalent lossless text.
3. **Render classes.** 136 classes / 875 methods / 110 constructors are present in IR but have no skeleton. Emit per-class Rust `struct`/`impl` porting skeletons with lifecycle/disposal annotations rather than pretending they are types-only.
4. **Preserve type parameters.** 58 generic declarations currently lose type parameter names/constraints. Add `typeParameters` to interfaces, classes, functions and aliases, then render Rust generics or explicitly mark unresolved variance/lifetime decisions.

## P0 — replace string-concatenation type conversion with a typed conversion layer

5. **Represent unions, intersections, indexed access and brands.** This lane has 174 union aliases, 43 intersection aliases, 7 `typeof` aliases and 8 branded aliases. Current output includes `TunnelInitFrameTunnelRequestFrame...` and `StringReadonlyBRANDB`. Acceptance: discriminated object unions become serde-tagged Rust enums; non-trivial unions/intersections become explicit unsupported-conversion diagnostics rather than invented identifiers; brands become transparent newtype placeholders.
6. **Stop flattening async types.** `Promise<T>` is unwrapped even for 12 non-async top-level functions; 22 async-generator constructs have no stream representation. Acceptance: future/stream/cancellation shapes are explicit in the skeleton index, and unsupported async shapes are diagnostics rather than synchronous-looking signatures.

## P1 — carry all assigned evidence and preserve ownership boundaries

7. **Separate code extraction from asset carrying.** `ts2rust_bundle.py:50` drops 29 CSS files and one Python native helper: 4,263 lines / 143,007 bytes. Acceptance: bundle manifest carries byte-exact asset entries with role (`style`, `native-helper`, `locale`, etc.) even when they are not TypeScript AST inputs.
8. **Emit per-package/per-source modules.** Current single-file output has 34 duplicate type declarations and 64 duplicate function declarations (`Config` 17 times, `apply` 25 times). Acceptance: deterministic module paths mirror crate/target scope and source path, with no global namespace collisions.
9. **Parse public API composition.** 118 export declarations, 21 export assignments and 37 module augmentations need structured clauses/members. Acceptance: public export inventory is exact, including type-only re-exports, defaults and `declare module` augmentation.

## P1 — bind conversion to oracle evidence

10. **Generate a fixture matrix.** The scan found 560 executable oracle files (543 TypeScript/JavaScript spec/e2e plus 17 Python native tests) and 169 test-tree fixture-related files, but seven packages have no direct executable oracle. Acceptance: each target scope has explicit oracle paths and behavior categories, or a named `no-direct-oracle` gap.

These changes are pipeline strengthening, not implementation migration: they improve deterministic extraction/rendering evidence while leaving semantic Rust/GPUI design decisions explicit.
