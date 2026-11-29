# fleet55 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (exact direct central `gpui-rust-rewrite` snapshot).
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Immediate fleet54 baseline candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; prior fleet45 overlap candidate: `94dca89161d346718661593dcac0d0b06be36273`.

## Verdict

**FAIL — the four fleet54/fleet45 Start-card defects are still residual at exact candidate `973e2052`.** The immutable GPUI candidate source still composes fixed guide cards in exactly this order: **Workspace files → New terminal → More tools**. There is no Browser card between New terminal and More tools, despite Browser guide copy existing in the candidate locale table and despite the candidate's separate Rust web shell containing a Browser guide row. The Workspace files shortcut chip remains hardcoded to `⌥ ⌘ P` on macOS rather than the oracle live shortcut catalog's desktop-macOS `⌘P` default. The scrollable guide still uses plain GPUI `.justify_center()` rather than the oracle's CSS `justify-content: safe center`. `open_dock_page` still returns early for an existing Files/Browser page before guide-close control flow.

The post-fleet54 central changes did **not** fix this lane's relevant regions: the complete guide composition is byte-identical to fleet54, `open_dock_page` is byte-identical to fleet54/fleet45, the empty More-menu entries block is byte-identical to fleet54/fleet45, and the trailing lift block is byte-identical to fleet54/fleet45. Line numbers shifted because unrelated surrounding code changed; bytes did not. See `static-analysis.json`.

## Exact immutable-source comparison

Static facts were extracted only with `git show <commit>:path` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable checkout was not used for candidate facts.

| region | fleet45 line | fleet54 line | candidate line | comparison |
|---|---:|---:|---:|---|
| `open_dock_page` | 13902 | 13940 | 13891 | candidate byte-identical to fleet54 and fleet45, sha256 `6609c6a8…c495` |
| complete guide composition | 16182 | 16218 | 16169 | candidate byte-identical to fleet54, sha256 `387c60f6…094e`; not byte-identical to fleet45, but the fleet45 diff still has no Browser-card insertion |
| empty More-menu entries block | 16546 | 16579 | 16530 | candidate byte-identical to fleet54 and fleet45, sha256 `4876ed80…975f` |
| post-More trailing lift | 16616 | 16649 | 16600 | candidate byte-identical to fleet54 and fleet45, sha256 `2ec62b80…546e` |

Mechanical extraction from exact candidate source yields fixed card ids in this exact order:

1. `guide-entry-files-workspace` at `rust/apps/dsh-gpui/src/main.rs:16387`
2. `terminal-guide-entry` at `rust/apps/dsh-gpui/src/main.rs:16446`
3. `guide-entry-more-tools` at `rust/apps/dsh-gpui/src/main.rs:16478`

No `guide-entry-browser` exists anywhere in `main.rs`; the composition has no Browser `guide.title`, no Browser `guide.description`, and no browser artwork card. Browser English copy does exist at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49` (`Browser`, `Browse web pages`), so missing copy is not the cause. The candidate's own Rust web implementation does compose a Browser guide entry at `rust/crates/client/web/src/browser_app.rs:12996-13000`, making the native GPUI omission sharper. The More-tools overflow cannot supply it in GPUI either: `main.rs:16530` remains `let menu_entries: [SidebarMenuEntry<'_>; 0] = [];`.

## Oracle versus candidate references

### Required order and content

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens all guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20; English copy `New terminal` / `Run commands in the Session workspace` at `packages/client/ui-sidebar-terminal/src/client/locales.ts:36-37`.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first, then the More-tools menu/card.
- Oracle English copy: Browser/Browse web pages at `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`; Workspace files copy at `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`; More tools at `packages/client/ui-sidebar-right/src/client/locales.ts:92`.

Candidate:

- Workspace files card construction at `rust/apps/dsh-gpui/src/main.rs:16381-16442`.
- New terminal card construction immediately after it at `main.rs:16443-16476`.
- More-tools card construction immediately after New terminal at `main.rs:16477-16599`.
- No Browser card is constructed between them.

### Geometry

Passing rows:

- Card width 380, max-width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, border 0.5, radius XL, layer background, and fixed 26px icon box match oracle (`GuideBody.module.css:41-84`; candidate `main.rs:16387-16417`, `16446-16472`, `16478-16510`).
- Column gap 14, horizontal padding 24, vertical padding 14, vertical scrolling, 56px hero, 16px hero margin, and trailing collapsible 10% lift match oracle (`GuideBody.module.css:4-39`; candidate `main.rs:16169-16188`, `16600-16603`).

Failing geometry-affecting rows:

- Missing Browser removes an ordered described card and its 14px gap, shifting the centered chain relative to oracle.
- Oracle requires `justify-content: safe center` (`GuideBody.module.css:9-20`, especially line 16); candidate uses plain `.justify_center()` at `main.rs:16174`, so overflow can clip the top instead of falling back to start alignment.

The machine-readable row matrix is `pass-fail-matrix.json`; all ordinary geometry rows pass, while card order/Browser content, shortcut source, safe centering, and existing-page guide close fail.

### Shortcut source

Oracle `GuideBody.tsx:133,156` passes the live shortcut-catalog entry into the entry box. The files command default at `packages/client/ui-sidebar-files/src/client/index.ts:131-139` is desktop macOS `KeyP` with `primary` (`⌘P`); web uses primary+alt. Candidate hardcodes `vec!["⌥", "⌘", "P"]` at `main.rs:16376-16380` and renders it at `main.rs:16441`. The candidate does contain oracle-shaped Rust shortcut defaults in `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-83`, but the GPUI card does not consume that catalog. The native app's own ToggleFiles keybinding is `secondary-shift-f` at `main.rs:21178` and `21235`, so the chip is neither oracle-derived nor live-app-derived.

### Existing-page control flow

Oracle `GuideBody.tsx:138-142` opens/reveals the target with `replaceTab` and then closes the guide unconditionally. Candidate `open_dock_page` at `main.rs:13891-13923` finds an existing kind and executes `return key` at `13903` before guide-close logic at `13916-13920`; an already-open Files/Browser page is selected while the source guide remains open. The same helper is used for Files at `main.rs:13925-13928` and Browser at `main.rs:13930-13932`.

## Runtime freshness and serialization

Binary verification is recorded in `runtime/binary-verification.json` and `runtime/binary-verification-at-launch.json`:

- Manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` candidate commit: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; built at `2026-11-29T12:16:25.255056+00:00`.
- Initial verification: `2026-11-29T12:20:01Z`; pre-launch verification inside the serialized section: `2026-11-29T12:25:19Z`.
- `dsh` sha256 `df5df4789881795a4d2ff9a0eea0d618965aaabd88ce3957586b0e0d2ef3097b`, size 60,532,864 — matches manifest.
- `dsh-gpui` sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`, size 60,422,256 — matches manifest.

Runtime evidence is complete in `runtime/runtime-summary.json` and `runtime/actions.jsonl`:

- Lock `/tmp/dsh55-runtime-lock`: acquired by this lane/pid 9801 at `2026-11-29T12:25:19Z` after a 56.543s serialized wait; released at `2026-11-29T12:26:09Z`. No other lane's live lock was stolen or removed.
- Launch: `2026-11-29T12:25:19Z`, gpui pid 30489, using `/Users/devin/dsh-fleet55-runtime/dsh-gpui` and host `/Users/devin/dsh-fleet55-runtime/dsh`.
- command-J dock probe changed the right-dock region on attempt 1 at `2026-11-29T12:26:06Z`.
- Start screenshot: `2026-11-29T12:26:06Z`, sha256 `d67089507122747a0533aea23fbbcad52343a7960889483864085bd10c949f3c`.
- Process tree terminated, lock released, and isolated `home`, `instance`, `user-data`, and `workspace` runtime state removed. `ps -p 30489` had no remaining process after teardown.

Runtime visual result: exactly **Workspace files → New terminal → More tools** is visible. There is no fourth Browser card between New terminal and More tools. The Workspace files chip visibly shows **⌥ ⌘ P** on macOS. The first-run Preview Notice overlays part of the left side of the column, but it does not obscure card count, vertical order, right-side shortcut chips, or direct New-terminal→More-tools adjacency. `runtime/11-cards-zoom.png` shows the direct three-card sequence; `runtime/11-files-chip-zoom.png` shows option/command/P. The backend stderr ends with a WebSocket reset after teardown; it does not affect this visual evidence.

## Defect classification and reproduction

### D1-browser-card-missing — residual

Reproduce statically: inspect `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:rust/apps/dsh-gpui/src/main.rs` at `16169-16603`; fixed ids are only files/terminal/more. Reproduce visually: open a session Start tab in the native app; the card column has Workspace files, New terminal, More tools and no Browser card. Fleet54 overlap classification: **residual** (guide composition byte-identical to fleet54).

### D2-shortcut-chip-hardcoded-web-binding — residual

On macOS, the visible Workspace files chip is `⌥ ⌘ P`. Static source hardcodes it at `main.rs:16376-16380`; oracle desktop default is `⌘P` and oracle rendering uses the live shortcut catalog. Fleet54 overlap classification: **residual**.

### D3-unsafe-overflow-centering — residual

Make the right dock shorter than the guide content. Oracle CSS uses safe centering so overflow starts at the top and remains reachable; candidate `main.rs:16174` uses plain centering, so overflow can clip the leading edge. Fleet54 overlap classification: **residual**.

### D4-existing-files-page-leaves-guide-open — residual

Open Files once, return to a guide, and activate Workspace files again. The existing-page early return at `main.rs:13899-13903` bypasses guide close at `13916-13920`, leaving the guide open. The same helper is used for Browser at `main.rs:13930-13932`. Fleet54 overlap classification: **residual** (`open_dock_page` byte-identical to fleet54/fleet45).

No additional Start-card defect beyond these four was identified in this lane. In particular, the ordinary card dimensions/padding/gaps/icon boxes and trailing lift match the oracle mechanically; the failures are the missing Browser entry, wrong shortcut source/chip, unsafe centering, and existing-page close control flow.

## Artifact index

- `static-analysis.json` — exact immutable-source mechanical checks and cross-candidate region hashes.
- `candidate-numbered-excerpts.txt`, `candidate-browser-locale.txt`, `candidate-files-shortcut-defaults.txt`, `candidate-rust-web-browser-guide-excerpt.txt` — small exact candidate excerpts.
- `oracle-numbered-excerpts.txt` — exact oracle references.
- `guide-fleet45-diff.txt` — fleet45-to-candidate guide composition diff.
- `pass-fail-matrix.json` — row-level matrix.
- `source-search.txt` — exact grep evidence for card ids/menu/browser symbols.
- `runtime/binary-verification.json`, `runtime/binary-verification-at-launch.json` — manifest/hash verification.
- `runtime/runtime-summary.json`, `runtime/actions.jsonl`, `runtime/*.png`, `runtime/*.log` — serialized launch evidence.
- `commands.txt` — command record.
- `static_validate.py`, `runtime_validate.py`, `macgui.py` — small reproduction scripts used for this lane.
