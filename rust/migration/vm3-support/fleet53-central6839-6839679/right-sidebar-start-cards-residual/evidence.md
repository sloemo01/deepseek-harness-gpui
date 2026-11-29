# fleet53 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot).
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
Prior fleet45 candidate checked for overlap: `94dca89161d346718661593dcac0d0b06be36273`.

## Verdict

**FAIL — the four fleet45 Start-card defects remain residual at the exact candidate, with runtime confirmation for D1/D2 and immutable control-flow confirmation for D3/D4.** Immutable candidate source still composes the fixed guide cards in exactly this order: **Workspace files → New terminal → More tools**. There is no fixed Browser card between New terminal and More tools even though the browser English guide copy exists in the candidate locale table. The Workspace files shortcut chips are still hardcoded to `⌥/⌘/P` on macOS. The scrollable guide still uses plain GPUI `.justify_center()` rather than CSS `safe center`. `open_dock_page` still returns early for an existing Files/Browser page before guide-close control flow.

## Exact immutable-source comparison

`static-analysis.json` compares exact `git show <commit>:rust/apps/dsh-gpui/src/main.rs` regions, not the mutable checkout:

| region | fleet45 line | candidate line | byte comparison |
|---|---:|---:|---|
| `open_dock_page` | 13902 | 14057 | identical sha256 `7741b7ac…ff0c` |
| complete guide composition | 16182 | 16335 | changed only in unrelated artwork helper calls plus added `sync_workspace_watch(cx)` on the Files click |
| post-More trailing lift | 16613 | 16763 | identical sha256 `1b13eaf8…c6ea` |
| empty More-menu guide entries block | 16545 | 16695 | identical sha256 `ce0f9f08…d9d0` |

`guide-fleet45-diff.txt` contains the complete composition diff. It shows no insertion of a Browser card, no shortcut-catalog lookup, and no safe-centering change.

Mechanical extraction from the candidate composition yields fixed card ids in this exact order:

1. `guide-entry-files-workspace`
2. `terminal-guide-entry`
3. `guide-entry-more-tools`

No `guide-entry-browser` or browser guide title/description call exists in the composition. Candidate browser locale copy does exist at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:46-50` (`Browser`, `Browse web pages`), so missing copy is not the cause; missing composition is.

## Oracle versus candidate references

### Required order and content

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens all guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first, then the More-tools menu/card.
- Oracle English copy: Browser/Browse web pages at `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`; Workspace files copy at `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`.

Candidate:

- Workspace files card construction at `rust/apps/dsh-gpui/src/main.rs:16547-16609`.
- New terminal card construction immediately after it at `main.rs:16610-16642`.
- More-tools card construction immediately after New terminal at `main.rs:16643-16763`.
- No Browser card is constructed between them.

### Geometry

Passing rows:

- Card width 380, max-width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, border 0.5, radius XL, layer background, and fixed 26px icon box match oracle (`GuideBody.module.css:41-84`; candidate `main.rs:16551-16581`, `16610-16638`, `16643-16678`).
- Column gap 14, horizontal padding 24, vertical padding 14, vertical scrolling, 56px hero, 16px hero margin, and trailing collapsible 10% lift match oracle (`GuideBody.module.css:4-39`; candidate `main.rs:16335-16349`, `16763-16766`).

Failing geometry-affecting rows:

- Missing Browser removes an ordered described card and its 14px gap, shifting the centered chain relative to oracle.
- Oracle requires `justify-content: safe center` (`GuideBody.module.css:9-20`); candidate uses plain `.justify_center()` at `main.rs:16335-16341`, so overflow can clip the top instead of falling back to start alignment.

### Shortcut source

Oracle `GuideBody.tsx:133,156` passes the live shortcut-catalog entry into the entry box. The files command default at `packages/client/ui-sidebar-files/src/client/index.ts:131-139` is desktop macOS `KeyP` with `primary` (`⌘P`); web uses primary+alt. Candidate hardcodes `vec!["⌥", "⌘", "P"]` at `main.rs:16542-16546` and renders it at `main.rs:16607`. The candidate's own ToggleFiles keybinding is `secondary-shift-f` at `main.rs:21225` and `21282`, so the chip is neither oracle-derived nor live-app-derived.

### Existing-page control flow

Oracle `GuideBody.tsx:138-142` opens/reveals the target with `replaceTab` and then closes the guide unconditionally. Candidate `open_dock_page` at `main.rs:14057-14088` finds an existing kind and executes `return key` at `14065-14070` before guide-close logic at `14071-14087`; an already-open Files/Browser page is selected while the source guide remains open.

## Runtime freshness and serialization

Binary verification is recorded in `runtime/binary-verification.json`:

- Manifest `/Users/devin/dsh-fleet53-runtime/build-manifest.json` candidate commit: `6839679c8d6163bd9a392e397c242a1b385b661f`; built at `2026-11-29T10:56:56.692688+00:00`.
- Verified at `2026-11-29T11:01:54Z`.
- `dsh` sha256 `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size 59,119,360, mtime UTC `2026-11-29T10:56:56Z` — matches manifest.
- `dsh-gpui` sha256 `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size 59,335,328, mtime UTC `2026-11-29T10:56:56Z` — matches manifest.

Runtime launch evidence is complete in `runtime/runtime-summary.json` and `runtime/actions2.jsonl`:

- Lock `/tmp/dsh53-runtime-lock`: acquired by this lane/pid 50074 at `2026-11-29T11:04:47Z`, released `2026-11-29T11:05:39Z`. An earlier first attempt timed out during heavy fleet contention. An initial stale lock owned by dead pid 85948 was encountered; cleanup raced another lane's own stale-lock handling, so this lane left that directory alone and waited for later clean acquisition. No live lane lock was stolen.
- Launch: `2026-11-29T11:04:47Z`, gpui pid 51894. Backend reached Ready (`runtime/dsh-gpui.stderr2.log`).
- command-J dock probe changed the right-dock region on attempt 1 at `2026-11-29T11:05:37Z`.
- Start screenshot: `2026-11-29T11:05:37Z`, sha256 `3d3718b6f5d1bf39f60d21c3f58e3b8c30996eeb42cf677f472d523022e69f51`.
- Process tree terminated, lock released, and isolated `home`, `instance`, `user-data`, and `workspace` runtime state removed.

Runtime visual result: exactly **Workspace files → New terminal → More tools** is visible. There is no fourth Browser card between New terminal and More tools. The Workspace files chip visibly shows **⌥ ⌘ P** on macOS. The first-run Preview Notice overlays part of the left side of the column, but it does not obscure card count, vertical order, right-side shortcut chips, or direct New-terminal→More-tools adjacency. `runtime/11-cards-zoom.png` shows the direct three-card sequence; `runtime/11-files-chip-zoom.png` shows option/command/P.

## Reproduction steps at candidate

1. Inspect exact immutable source with `git show 6839679c8d6163bd9a392e397c242a1b385b661f:rust/apps/dsh-gpui/src/main.rs`.
2. In the guide composition at `main.rs:16335-16766`, observe fixed card order `guide-entry-files-workspace`, `terminal-guide-entry`, `guide-entry-more-tools`; there is no browser card.
3. On macOS, observe hardcoded Workspace files chips `⌥`, `⌘`, `P` at `main.rs:16542-16546`.
4. Make the right dock shorter than the guide: `main.rs:16340` uses plain `.justify_center()` rather than oracle safe centering.
5. Open Files once, return to a guide, and activate Workspace files again: the existing-page early return at `main.rs:14065-14070` bypasses guide close.

## Artifact index

- `static-analysis.json` — exact immutable source mechanical checks.
- `candidate-numbered-excerpts.txt`, `candidate-browser-locale.txt`, `candidate-keybinding-excerpts.txt` — small exact candidate excerpts.
- `oracle-numbered-excerpts.txt` — exact oracle references.
- `guide-fleet45-diff.txt` — fleet45-to-candidate guide composition diff.
- `pass-fail-matrix.json` — row-level matrix.
- `runtime/binary-verification.json` — manifest/hash verification.
- `runtime/` — serialized launch logs and screenshots when runtime acquisition completes.
- `commands.txt` — command record.
