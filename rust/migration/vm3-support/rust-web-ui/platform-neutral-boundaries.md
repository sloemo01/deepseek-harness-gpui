# Platform-neutral boundaries: GPUI versus Leptos

The browser product must share behavior with the native GPUI desktop product without forcing either shell to imitate the other's platform. The boundary is **state and view data are shared; input device plumbing and paint are adapters**.

The urgent structural reason is visible at integrated head `57a22bc1c9`: `dsh-ui-prelude` depends on GPUI (`rust/crates/ui-prelude/Cargo.toml:10-13`) while containing modules that are conceptually neutral (`layout.rs`, `markdown.rs`, parts of `composer.rs`, locale and theme types). Integrated feature crates contain many pure-looking files, but their manifests also depend on `dsh-ui-prelude`; for example chat separates substantial logic into `model.rs`, `projection.rs`, `process.rs` and `scroll.rs` while GPUI rendering remains in `view.rs`, `markdown_view.rs` and `transcript.rs`. The browser cannot import the current crate graph without pulling GPUI into WASM.

## Boundary matrix

| Area | Platform-neutral owner | GPUI adapter owns | Leptos/browser adapter owns |
|---|---|---|---|
| Session/workspace state | Client model crates: identity-stable session/workspace mirrors, stream/unary race resolution, commands, pagination and subscription lifetimes. Oracle architecture calls these React-free mirrors (`docs/subsystems/web-client.md:15,40`). | Subscribe to snapshots, focus native windows/panels, invoke commands from native menus/shortcuts. | Subscribe through Leptos signals/resources, invoke commands from DOM events, route browser tab/navigation state. |
| Conversation assembly | `ui-core/conversation`: durable/transient event folding, stable node identities, revisioning, grouping, streaming overlays. Existing seed: `ui-conversation/u117a/assembler.rs`. | Convert snapshots to native rows/cards. | Convert the same snapshots to DOM rows/cards. Never refold events independently. |
| Chat view model | `ui-core/chat`: row type, process grouping, token formatting, expansion state semantics. Seeds: `ui-chat/u115a/model.rs`, `projection.rs`, `process.rs` and `scroll.rs`. | GPUI layout/paint/hitboxes/markdown/native scrolling in `view.rs`/`markdown_view.rs`/`transcript.rs`. | DOM layout/paint/focus/semantic HTML/markdown/browser scrolling. |
| Composer draft | `ui-core/composer`: text normalization, UTF offset mapping, selection/undo, references/quotes/chips, command claims, draft persistence shape. Existing GPUI `Draft` keeps byte offsets and Unicode segmentation in `ui-prelude/src/composer.rs`; oracle `SubmitMachine` is explicitly zero React/DOM/Cordis. | Native input method events, key events, caret rendering, platform text insertion, OS paste. | `contenteditable` or controlled input, browser compositionstart/end, selection API, paste/drop events. Browser must reconcile UTF-16 DOM selection with neutral UTF-8/grapheme offsets. |
| Submit machine | `ui-core/composer`: phases `plain/claimed/adjudicating/submitting/sending`, frozen attempts, effects and cancellation. | Execute effects through native commands; render native read-only/error states. | Execute the same effects through Remote client commands; render DOM read-only/error states. |
| Markdown | `ui-core/markdown`: parsed node tree, source offsets, streaming freeze/append identity. `ui-prelude/src/markdown.rs` already uses pulldown-cmark and drops raw HTML. | Native text spans/code blocks/link hit handling/math rendering if supported. | Safe DOM nodes, syntax highlighting classes, link click policy, math/font rendering. Never assign raw source HTML to `inner_html`. |
| Scrolling/virtualization | `ui-core/scroll`: follow-bottom intent, anchor compensation, prepend/append adjustment, visibility windows and row measurement contracts. Existing seed: `ScrollFollow` algorithm in `ui-prelude/src/scroll.rs`, but it currently uses GPUI `Pixels`/`ScrollHandle`. | `ScrollHandle`, native pixel units, viewport measurement and row hit rendering. | DOM `scrollTop`, `ResizeObserver`, browser pixel units, row recycling/windowing and `requestAnimationFrame` measurement. |
| Keyboard shortcuts | `ui-core/shortcuts`: command registration, default bindings, chord/physical-key data, conflict and disabled-state policy. Oracle: shortcuts owner is window-local command registration (`docs/subsystems/web-client.md:7`). | GPUI `KeyBinding`, OS menu accelerators, native focus/IME behavior. | DOM `KeyboardEvent`, browser-reserved key rules, focus trap/top-layer arbitration, OS/browser differences. |
| Localization | `ui-core/locale`: locale identity, catalogs, fallback order, interpolation data and copy keys. GPUI unit README says generated locale tables fall back `language → en → zh` and missing keys render as `namespace:key`. | Font registration/fallback/shaping and native rendering. | DOM font loading/CJK fallback/browser text shaping. Neither adapter edits copy. |
| Themes/assets | `ui-core/theme`: token values, color-scheme preference, asset identity, density and platform-independent geometry. | GPUI palette conversion, font bytes, SVG raster/vector rendering, native vibrancy/transparency. | CSS variables, static CSS, browser font loading, SVG/DOM image rendering. No separate token forks. |
| Layout | `ui-core/layout`: width constants, `compute_columns`, clamping, drawer/docked/autocollapse intent. | GPUI window viewport, drag hitboxes, native minimum window size and chrome. | CSS grid/flex sizing, pointer capture, resize observer, browser viewport, responsive behavior. |
| Slots/composition | Neutral registry concepts: contribution identity, ownership, disposal, slot names and authorization. | GPUI root composition and native plugin view adapters. | Leptos root composition and browser plugin view adapters. First Rust web version statically compiles official contributions; no JavaScript script-realm. |
| Attachments/drag-drop | `ui-core/composer` and file-upload client contract: attachment IDs, upload state, cancellation/retry semantics and size/type validation inputs. | OS file drag, native file paths where available, native pasteboard and security-scoped access. | Browser `File`, `DataTransfer`, paste/drop events, file picker. Browser never trusts or exposes arbitrary host paths. |
| Streaming events | Protocol/client model crates: exact event wire types, sequence/cursor validation, reconnect acceptance, cancellation and ordered publication. | Native redraw throttling and widget invalidation. | Leptos signal batching/memoization and DOM update throttling. Neither adapter reorders or coalesces durable events semantically. |
| Settings/forms | Owning settings feature crates: schema, dirty/validation state, actions and copy keys. | Native controls and settings window/panels. | DOM forms/controls, focus/validation presentation and browser autocomplete semantics. |
| Window/shell behavior | Mostly not shared. | Single instance, deep links, tray, native menus, close-to-background, quit/update choreography, native titlebar/traffic lights, OS activation. | Tab visibility, document title, beforeunload/refresh, browser history where exposed, copy/paste permissions, download behavior. Do not fake desktop shell behavior in browser. |
| Browser boot | Host boot document contract and typed boot JSON are shared as wire data. | Not applicable to GPUI; desktop host has its own parent/child secret path. | WASM module loading, panic display, browser storage seed, generated wasm-bindgen glue execution. |

## Rules by layer

### Neutral code may

- use serde-compatible data, branded IDs, deterministic state machines and explicit effect enums;
- use standard time/duration abstractions only when wasm-compatible or abstracted;
- expose immutable snapshots with stable identities/revisions;
- return effects for adapters instead of performing platform I/O;
- be tested on host Rust with pure fixtures.

### Neutral code may not

- import GPUI, Leptos, `web-sys`, DOM types, native window types or platform pixels;
- read browser storage or host files directly;
- depend on Tokio merely for clocks/cancellation; use futures/core abstractions or injected clocks;
- render HTML, markdown or strings with shell-specific styling baked in;
- assume JavaScript `undefined`; represent omitted versus null explicitly at wire boundaries.

### GPUI adapter may

- use `gpui` types, native window/focus/input/scroll/menu/tray APIs;
- translate neutral geometry into `Pixels` and native hitboxes;
- tune redraw frequency as long as visible event order and state are unchanged;
- keep shell-only behavior in `apps/dsh-gpui`/desktop host crates.

### Leptos adapter may

- use DOM events, `web-sys`, CSS, browser storage and generated wasm-bindgen glue;
- translate neutral geometry into CSS px/layout;
- use Leptos signals, memos, resources and effects to bind snapshots;
- use browser virtualization/measurement where DOM layout requires it;
- keep browser shell-only behavior in `dsh-client-web` or `dsh-client-ui-leptos/platform`.

## Immediate extraction priorities

1. **Dependency extraction before visual conversion.** `ConversationAssembler`, chat projections/process/scroll logic, workspace tree/navigation logic and the connection recovery state machine are already close to neutral, but inaccessible to WASM because of their crate dependency graphs. Move or feature-gate them before translating JSX.
2. **Composer unification.** The oracle `SubmitMachine` and Rust GPUI `Draft` are separately useful. Create one neutral contract rather than letting browser and desktop behavior diverge.
3. **Scroll abstraction.** Replace GPUI `Pixels` in the algorithmic core with a numeric scalar or associated unit type; keep `ScrollHandle` application in GPUI and DOM scroll application in Leptos.
4. **Theme/locale data.** Move catalogs, tokens and asset identity before visual lanes so both adapters consume identical copy and color data.
5. **Slot registry data.** Preserve ownership/disposal and composition metadata neutrally even though first browser implementation statically compiles official contributions.

## Consequences for migration lanes

TS2RUST JSX IR should not drive behavior duplication. For every TSX root:

1. identify the neutral props/state machine it consumes;
2. port or reuse that neutral logic in `ui-core` or the owning feature crate;
3. translate only element structure, accessibility attributes, DOM events and CSS identity into the Leptos adapter;
4. keep GPUI rendering behaviorally equivalent through shared snapshots, not by copying Leptos logic.

The sample generated for this artifact demonstrates why this matters: `AppFrame.tsx` contributes pointer capture and grid structure, while `columns.ts` contributes the reusable solver; `InputBar.tsx` contributes browser/editor structure, while `machine.ts` and `draft.ts` contribute reusable semantics.
