# TS2RUST conversion-quality notes — Settings/More

## High-level conversion pattern

The baseline uses a mixed conversion pattern: some Oracle TypeScript behavior became substantial Rust model/view units (`ui-settings-general/u158a`, `ui-settings-account/u152b`, `ui-settings-models/u155b/u155c`, `ui-agent-preset/u154a/u154b`, `ui-plugin-manager/u153a/u153b/u153c`), while ownership-assigned primary scopes often remain generated placeholders. The native executable is a separate hand-written shell and does not consume those units. This creates a dangerous audit shape: **large Rust line counts do not imply product parity**.

## Important unhandled or partially handled constructs

1. **React slot/factory composition.** Oracle behavior depends on `settings.section`, `settings.section.view`, `settings.section.icon`, `settings.general.item`, entry-customization action slots, plugin tabs/items/config slots and exact context-menu target kinds. Rust functions often accept `AnyElement` or row arrays, but that is not equivalent: registration ordering, scoped authorization, dynamic late injection, identity, locale refresh, disposal and fallback semantics are missing.
2. **JSX component trees.** Many TSX components were decomposed into Rust models plus render functions rather than mechanically converted. This can be appropriate, but the conversion must preserve conditional child structure and interaction state. Concrete visible divergence: sidebar More renders all panels inline instead of oracle unpinned entries in a portal menu; desktop channel uses pills rather than the oracle menu; Settings modal hard-codes desktop dimensions.
3. **Hooks and inject faces.** Oracle components receive framework-bound hooks (`useStore`, `usePermission`, `useAccount`, `usePluginManager`) and callback-only inject faces. Rust units commonly define traits/controllers but leave adapters to integrators. No adapter means no persistence, remote invalidation, cancellation, revision fencing, or live re-render.
4. **DOM portal/modal/focus semantics.** Oracle uses portals, `useModalLayer`, autofocus, focus restoration, scrollIntoView, aria roles/names, inert underlays and menu typeahead/keyboard behavior. GPUI render functions do not by themselves reproduce these semantics. Several READMEs explicitly require an external modal host or accessibility integration.
5. **CSS responsive/layout semantics.** Oracle Settings has a below-768px full-viewport/horizontal-rail variant; Rust uses fixed `824×800` constants. Plugin manager header measurement, smooth highlight scrolling, grid/card layouts and visual states also remain assembly work.
6. **Async effect lifecycles.** Oracle operations encode cancellation, single-flight loads, newest-load-wins, revision fencing, refused writes, reconnect invalidation, close-before-settle notifications, and destructive-operation retention. Rust has some pure reducers/controllers, but Host executor bindings are the behavioral half and are not present end to end.
7. **Localization runtime registration.** Copy tables are often converted well, sometimes verbatim across eight languages. However `ui-plugin-manager/u159a/README.md` says the shared Catalog has no runtime namespace registration; the conversion must preserve registration-owned dictionaries, fallback chain, interpolation, locale-change re-registration and plugin-provided languages, not just static tables.
8. **Assets.** Oracle package-local SVG/WebP/data-url artwork and theme/locale variants cannot be represented by icon constants alone. Rust has asset path constants in account onboarding but no evidence of a closed runtime asset pipeline for these feature assets.
9. **Keyboard input fidelity.** Shortcut capture depends on physical key codes, modifier transitions, composition/IME and AltGraph. `ui-shortcuts/u142c/README.md` explicitly warns that the GPUI fallback maps logical names and lacks full platform event metadata.
10. **Exact context-menu target kinds.** Oracle `session` and `sessionHeader` are distinct target kinds. A generic Rust “session menu” conversion would be a parity defect; target-kind filtering must remain exact.

## IR implications

- The IR needs first-class representation of **declared slots, factory slots, keyed/single/list cardinality, scoped ownership, registration ids/orders, dispose handles, and late injection**. Treating rendered children as plain arrays loses the product contract.
- The IR needs effect edges for **Host remote calls, settings mirror mutations, credential writes, clipboard/browser/platform services, timers, cancellation, reconnect/reset invalidation, and analytics**. Pure state-machine conversion without these edges is incomplete.
- JSX-to-GPUI conversion must retain **accessibility and focus facts** as explicit IR attributes; they are not recoverable from visual layout alone.
- Locale dictionaries are table-convertible, but **lookup policy is behavior** and should be represented/tested separately from message text.
- Placeholder units should be machine-detectable release blockers. The current placeholder text is consistent and easy to scan, but ownership metadata still points at some placeholder scopes even when sibling split units contain implementation; validation must report both the declared owner deficit and the sibling partial implementation.

## Validation guidance

Use oracle package tests as behavior oracles rather than screenshot-only comparison. Minimum matrix: dynamic registration/unregistration, locale switch, narrow/wide shell, keyboard-only operation, Host write refusal/stale revision, reconnect reset, close-before-settle toast, destructive confirm cancel/confirm, empty/loading/error, and platform feature availability. Only after those pass are pixel/visual diffs meaningful.
