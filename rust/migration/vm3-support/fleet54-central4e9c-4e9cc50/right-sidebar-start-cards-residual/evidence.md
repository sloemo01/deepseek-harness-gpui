# fleet54 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (exact direct central `gpui-rust-rewrite` snapshot).
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Immediate fleet53 baseline candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`; prior fleet45 overlap candidate: `94dca89161d346718661593dcac0d0b06be36273`.

## Verdict

**FAIL — all four Start-card defects are still residual at exact candidate `4e9cc501`.** The exact immutable candidate source still composes fixed guide cards in exactly this order: **Workspace files → New terminal → More tools**. There is no fixed Browser card between New terminal and More tools even though the browser English guide copy exists in the candidate locale table. The Workspace files shortcut chips remain hardcoded to `⌥ ⌘ P` on macOS rather than the live shortcut catalog's desktop-macOS `⌘P` default. The scrollable guide still uses plain GPUI `.justify_center()` rather than the oracle's CSS `justify-content: safe center`. `open_dock_page` still returns early for an existing Files/Browser page before guide-close control flow.

The post-fleet53 central changes did not fix this lane's relevant regions: the candidate guide composition is byte-identical to fleet53, the `open_dock_page` region is byte-identical to fleet53/fleet45, and the empty More-menu entries block is byte-identical to fleet53/fleet45. See `static-analysis.json`.

## Exact immutable-source comparison

Static facts were extracted only with `git show <commit>:path` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable checkout was not used for candidate facts.

| region | fleet45 line | fleet53 line | candidate line | comparison |
|---|---:|---:|---:|---|
| `open_dock_page` | 13902 | 14057 | 13940 | candidate byte-identical to fleet53 and fleet45, sha256 `6609c6a8…c495` |
| complete guide composition | 16182 | 16335 | 16218 | candidate byte-identical to fleet53, sha256 `387c60f6…094e`; changed versus fleet45 only in unrelated composition details, with no Browser-card insertion |
| empty More-menu entries block | 16546 | 16696 | 16579 | candidate byte-identical to fleet53 and fleet45, sha256 `4876ed80…975f` |
| post-More trailing lift | 16616 | 16766 | 16649 | candidate byte-identical to fleet53 and fleet45, sha256 `2ec62b80…546e` |

Mechanical extraction from exact candidate source yields fixed card ids in this exact order:

1. `guide-entry-files-workspace` at `rust/apps/dsh-gpui/src/main.rs:16436`
2. `terminal-guide-entry` at `rust/apps/dsh-gpui/src/main.rs:16495`
3. `guide-entry-more-tools` at `rust/apps/dsh-gpui/src/main.rs:16527`

No `guide-entry-browser` exists anywhere in `main.rs`; the composition has no Browser `guide.title`, no Browser `guide.description`, and no browser artwork card. Browser English copy does exist at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49` (`Browser`, `Browse web pages`), so missing copy is not the cause; missing composition is. The More-tools overflow cannot supply it either: `main.rs:16579` is still `let menu_entries: [SidebarMenuEntry<'_>; 0] = [];`.

## Oracle versus candidate references

### Required order and content

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens all guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first, then the More-tools menu/card.
- Oracle English copy: Browser/Browse web pages at `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`; Workspace files copy at `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`.

Candidate:

- Workspace files card construction at `rust/apps/dsh-gpui/src/main.rs:16434-16491`.
- New terminal card construction immediately after it at `main.rs:16493-16525`.
- More-tools card construction immediately after New terminal at `main.rs:16526-16649`.
- No Browser card is constructed between them.

### Geometry

Passing rows:

- Card width 380, max-width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, border 0.5, radius XL, layer background, and fixed 26px icon box match oracle (`GuideBody.module.css:41-84`; candidate `main.rs:16436-16464`, `16495-16521`, `16527-16560`).
- Column gap 14, horizontal padding 24, vertical padding 14, vertical scrolling, 56px hero, 16px hero margin, and trailing collapsible 10% lift match oracle (`GuideBody.module.css:4-39`; candidate `main.rs:16218-16236`, `16646-16650`).

Failing geometry-affecting rows:

- Missing Browser removes an ordered described card and its 14px gap, shifting the centered chain relative to oracle.
- Oracle requires `justify-content: safe center` (`GuideBody.module.css:9-20`); candidate uses plain `.justify_center()` at `main.rs:16223`, so overflow can clip the top instead of falling back to start alignment.

### Shortcut source

Oracle `GuideBody.tsx:133,156` passes the live shortcut-catalog entry into the entry box. The files command default at `packages/client/ui-sidebar-files/src/client/index.ts:131-139` is desktop macOS `KeyP` with `primary` (`⌘P`); web uses primary+alt. Candidate hardcodes `vec!["⌥", "⌘", "P"]` at `main.rs:16425-16429` and renders it at `main.rs:16490`. The candidate does contain oracle-shaped Rust shortcut defaults in `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-83`, but the GPUI card does not consume that catalog. The native app's own ToggleFiles keybinding is `secondary-shift-f` at `main.rs:21223`, so the chip is neither oracle-derived nor live-app-derived.

### Existing-page control flow

Oracle `GuideBody.tsx:138-142` opens/reveals the target with `replaceTab` and then closes the guide unconditionally. Candidate `open_dock_page` at `main.rs:13940-13972` finds an existing kind and executes `return key` at `13948-13952` before guide-close logic at `13965-13970`; an already-open Files/Browser page is selected while the source guide remains open.

## Runtime freshness and serialization

Binary verification is recorded in `runtime/binary-verification.json`:

- Manifest `/Users/devin/dsh-fleet54-runtime/build-manifest.json` candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; built at `2026-11-29T11:33:17.537254+00:00`.
- Verified at `2026-11-29T11:35:06Z` before launch.
- `dsh` sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size 59,126,688 — matches manifest.
- `dsh-gpui` sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size 59,442,784 — matches manifest.

Runtime evidence is complete in `runtime/runtime-summary.json` and `runtime/actions2.jsonl`:

- Lock `/tmp/dsh54-runtime-lock`: acquired by this lane/pid 24432 at `2026-11-29T11:36:04Z`, released at `2026-11-29T11:36:58Z`. No other lane's live lock was stolen. (The inherited driver logs a `wait_seconds` field that is actually its 1 ms loop count; the wall-clock timestamps are authoritative.)
- Launch: `2026-11-29T11:36:04Z`, gpui pid 49295, using `/Users/devin/dsh-fleet54-runtime/dsh-gpui` and host `/Users/devin/dsh-fleet54-runtime/dsh`.
- command-J dock probe changed the right-dock region on attempt 1 at `2026-11-29T11:36:56Z`.
- Start screenshot: `2026-11-29T11:36:56Z`, sha256 `035104f957a8a9f958cd993713043b3bc3d7aab1df40dd810f82a45bbe53b3ca`.
- Process tree terminated, lock released, and isolated `home`, `instance`, `user-data`, and `workspace` runtime state removed.

Runtime visual result: exactly **Workspace files → New terminal → More tools** is visible. There is no fourth Browser card between New terminal and More tools. The Workspace files chip visibly shows **⌥ ⌘ P** on macOS. The first-run Preview Notice overlays part of the left side of the column, but it does not obscure card count, vertical order, right-side shortcut chips, or direct New-terminal→More-tools adjacency. `runtime/11-cards-zoom.png` shows the direct three-card sequence; `runtime/11-files-chip-zoom.png` shows option/command/P.

## Defect classification and reproduction

### D1-browser-card-missing — residual

Reproduce statically: inspect `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:rust/apps/dsh-gpui/src/main.rs` at `16218-16650`; fixed ids are only files/terminal/more. Reproduce visually: open a session Start tab in the native app; the card column has Workspace files, New terminal, More tools and no Browser card.

### D2-shortcut-chip-hardcoded-web-binding — residual

On macOS, the visible Workspace files chip is `⌥ ⌘ P`. Static source hardcodes it at `main.rs:16425-16429`; oracle desktop default is `⌘P` and oracle rendering uses the live shortcut catalog.

### D3-unsafe-overflow-centering — residual

Make the right dock shorter than the guide content. Oracle CSS uses safe centering so overflow starts at the top and remains reachable; candidate `main.rs:16223` uses plain centering, so overflow can clip the leading edge.

### D4-existing-files-page-leaves-guide-open — residual

Open Files once, return to a guide, and activate Workspace files again. The existing-page early return at `main.rs:13948-13952` bypasses guide close at `13965-13970`, leaving the guide open. The same helper is used for Browser at `main.rs:13979-13981`.

No additional Start-card defect beyond these four was identified in this lane.

## Artifact index

- `static-analysis.json` — exact immutable source mechanical checks and cross-candidate region hashes.
- `candidate-numbered-excerpts.txt`, `candidate-browser-locale.txt`, `candidate-files-shortcut-defaults.txt` — small exact candidate excerpts.
- `oracle-numbered-excerpts.txt` — exact oracle references.
- `guide-fleet45-diff.txt` — fleet45-to-candidate guide composition diff.
- `pass-fail-matrix.json` — row-level matrix.
- `runtime/binary-verification.json` — manifest/hash verification.
- `runtime/runtime-summary.json`, `runtime/actions2.jsonl`, `runtime/*.png`, `runtime/*.log` — serialized launch evidence.
- `commands.txt` — command record.
