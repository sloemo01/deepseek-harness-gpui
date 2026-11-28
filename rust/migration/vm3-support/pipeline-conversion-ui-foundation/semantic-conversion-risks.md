# Semantic conversion risk register — lane `ui-foundation`

Baseline: `gpui-rust-rewrite@4e26708c6b`. Pipeline command:
`python3 rust/tools/ts2rust_bundle.py --assignments rust/migration/lanes.json --lane ui-foundation --repo-root /Users/devin/repos/deepseek-harness --tools-root /Users/devin/repos/deepseek-harness-gpui --out /tmp/ts2rust-validation-ui-foundation` (run from `/Users/devin/repos/deepseek-harness-gpui`, exit 0).

Scan method: regex scan of all 587 extracted sources (see `analyze.py` / `riskscan-detail.json` for the per-file hit lists). Counts below are files-with-hits / total-hits.

## R1 — Plugin registration effects and lifecycle/disposal (94 files / 198 hits) — HIGH

Cordis plugins register via `ctx.effect()`, `ctx.on()`, `ctx.slots.register(...)` inside `export function apply`; disposal is ownership-critical (HMR-safety). Examples:
- `packages/client/ui-slots/src/` (the slots machinery itself, 2061 declared loc)
- `packages/client/modules/src/client/entry-lifecycle.ts` — plugin entry lifecycle
- `packages/client/hmr/src/client/index.ts` — HMR plugin events

Rust/GPUI has no direct analogue of cordis scoped effects; the IR preserves bodies as text but the skeleton renders nothing for classes or for the apply-closure registration pattern. Conversion risk: registration/disposal pairing must be redesigned, not transliterated. The pipeline provides no checklist keyed to `ctx.effect`/`ctx.on` sites.

## R2 — Event maps and declaration merging (83 files / 130 hits) — HIGH

`declare module` augmentation (`ModuleDeclaration`: 114 extracted) carries cordis service-injection and event-map merging, e.g. `packages/client/hmr/src/plugin-events.ts` (`PluginEventsNamespace`). These are merge-extensible by design across packages; a Rust port needs a global inventory of contributions per event map, but the extractor captures them only as opaque text blobs and the skeleton drops them entirely (finding EXTRACT-MODULE-AUG-007). Risk: silently incomplete event enums/traits in Rust.

## R3 — JSX/render behavior (482 JSX roots in 146 .tsx files) — HIGH

`components.generated.jsxmap` preserves element trees and prop expressions as raw text, but:
- Props expressions embed closures, `.map()` renders, spread attrs (`...x` recorded as `'spread'`), conditional renders — all require manual GPUI redesign. Example: `packages/client/locale/src/client/LanguageRow.tsx` root has nested `anchor` JSX inside a prop expression — embedded JSX-inside-prop is text, not a tree node.
- 25 arrow-function components (e.g. `packages/client/ui-primitives/src/DisclosureRow.tsx`) are variable statements — absent from `functions.generated.rs` entirely (finding SKEL-VAR-002), though their JSX roots do appear in the jsxmap.
- React hooks (`useState`, `useSyncExternalStore` equivalents), the framework-provided `useSession`/`useStore`/`renderSlot` seats, and store subscriptions have no GPUI analogue; nothing in the pipeline inventories hook usage.

## R4 — CSS modules and assets (108 css files; 137 importing sources) — HIGH

All `.module.css` are excluded from the bundle (finding BUNDLE-CSS-010). Visual parity of packages like `dsh-client-ui-primitives` (161 assigned files, 18,997 loc — the lane's largest) depends on exact CSS translation, which is fully manual today. Asset imports (`.svg/.png`, e.g. artwork in `packages/client/ui-primitives/src/icons/artwork.ts`, `WHALE_ARTWORK` in `packages/client/ui-brand-official/src/client/home-whale/artwork.ts`) are const-variable exports missing from the function skeleton.

## R5 — Serde shape / wire boundaries (61 files / 132 hits) — HIGH

`packages/client/connection/src/rpc-schema.ts`, `connect-protocol.ts`, `api-path.ts` define the exact JSON wire contract (rpcId strictly bidirectional per repo rules). Skeleton rendering is lossy: 70/2220 struct fields collapse to `serde_json::Value`, `number`→`f64` regardless of integer semantics, generics stripped (finding SKEL-GENERICS-004), `extends` dropped (SKEL-HERITAGE-005). `RpcRequest`/`RpcResponse` are generic interfaces — they render as empty structs. Any of these defects silently breaking wire compat would be invisible in the skeleton; requires oracle-driven serialization fixtures.

## R6 — Async streams / generators / sockets (37 files / 180 hits) — MEDIUM-HIGH

`packages/client/connection/src/client/socket.ts` (WebSocket), `remote-connection` streaming. Only 19/1258 extracted function declarations are `async`; the skeleton preserves the async keyword for those but `Promise<T>` return types are unwrapped silently for non-async-declared functions, and `AsyncIterable`/generator protocols have no skeleton representation. Rust needs explicit `Stream`/`channel` design decisions per site.

## R7 — Class lifecycle and service inheritance (75 classes / 611 methods) — MEDIUM-HIGH

Service classes e.g. `ConnectionAuthentication extends Service` (`packages/client/connection/src/authentication.ts`) carry constructor-injected `ctx`, private state, disposal. Zero skeleton rendering (SKEL-CLASS-001); conversion is fully manual and the IR is the only oracle. Inheritance (`extends Service`, `heritage` arrays) is captured in IR but has no Rust rendering guidance.

## R8 — Error typing (112 files / 421 hits) — MEDIUM

`HarnessError` typed failures, `try/catch` boundaries. TS `catch` is untyped; Rust needs explicit error enums. The pipeline does not flag throw/catch sites; counts here are scan-only. NoHarnessError-specific handling exists in types.generated.rs.

## R9 — Localization (67 files / 771 `t('...')` hits) — MEDIUM

`packages/client/locale/src/locales/{de,en,es,fr,ja,pt,ru,zh}.ts` are large dictionary modules exported as const objects (variable statements — absent from skeleton). Locale-owned copy rules mean key sets must match exactly; the pipeline gives no key-inventory extraction. `t()` call sites are embedded in JSX expression text within the jsxmap.

## R10 — Branded/opaque types (9 files / 11 hits) — MEDIUM

`Branded<B>` usages collapse through `upperCamel` to unbranded names, erasing the opacity invariant the repo requires for cross-boundary ids. Small count in this lane but high consequence where present (connection/rpc ids).

## R11 — process.env build-time configuration (5 files / 5 hits) — LOW

`process.env.DSH_CLIENT_*` static build-time reads — need explicit Rust build/config decisions; trivially few sites.

## Verified non-risks

- Zero `enum` declarations exist in lane sources, so 0 skeleton enums is correct parity.
- File-level extraction is complete: 587/587 TS files, zero parse diagnostics (see `parsecheck.mjs` output embedded in `conversion-quality.json`).
