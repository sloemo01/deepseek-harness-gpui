# fleet56 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `71192adb8480ad4c6102f808a241edc620829e61` (exact direct central `gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Immediate fleet55 baseline candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; prior fleet45 overlap candidate: `94dca89161d346718661593dcac0d0b06be36273`.

## Verdict

**FAIL — all four fleet55/fleet45 Start-card defects are residual at exact candidate `71192adb`.** Immutable candidate source still composes fixed guide cards in exactly this order: **Workspace files → New terminal → More tools**. No Browser card exists between New terminal and More tools, even though Browser guide copy exists in the candidate locale table and the oracle registers Browser at order 30. The Workspace files shortcut chip remains hardcoded to `⌥ ⌘ P` on macOS rather than the live shortcut catalog desktop-macOS default `⌘P`. The scrollable guide uses plain GPUI `.justify_center()` instead of the oracle CSS `justify-content: safe center`. `open_dock_page` still returns early for an existing Files/Browser page before guide-close control flow.

This is not copied forward merely from fleet55: the exact candidate regions were re-extracted from `git show 71192adb...:rust/apps/dsh-gpui/src/main.rs`. The complete guide composition is **byte-identical** to fleet55 candidate `973e2052` (`sha256 387c60f642063b6981a73f07518fcca53519647330d29c2bdc9547312fcc094e`); `open_dock_page`, the empty More-menu entries block, and the trailing lift block are byte-identical to both fleet55 and fleet45. Line numbers shifted only with surrounding unrelated edits. No scoped fix and no new scoped regression was found.

## Exact immutable-source comparison

Static facts were extracted only with `git show <commit>:path` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used for candidate facts.

| region | fleet45 line | fleet55 line | candidate line | candidate comparison |
|---|---:|---:|---:|---|
| `open_dock_page` | 13902 | 13891 | 13896 | byte-identical to fleet55/fleet45, sha256 `6609c6a8…c495` |
| complete guide composition | 16182 | 16169 | 16174 | byte-identical to fleet55, sha256 `387c60f6…094e`; not byte-identical to fleet45 but still no Browser insertion |
| empty More-menu entries block | 16546 | 16530 | 16535 | byte-identical to fleet55/fleet45, sha256 `4876ed80…975f` |
| post-More trailing lift | 16616 | 16600 | 16605 | byte-identical to fleet55/fleet45, sha256 `2ec62b80…546e` |

Mechanical extraction from exact candidate source yields fixed card ids in this exact order:

1. `guide-entry-files-workspace` at `rust/apps/dsh-gpui/src/main.rs:16392`
2. `terminal-guide-entry` at `rust/apps/dsh-gpui/src/main.rs:16451`
3. `guide-entry-more-tools` at `rust/apps/dsh-gpui/src/main.rs:16483`

No `guide-entry-browser` exists anywhere in candidate `main.rs`; the guide composition has no Browser `guide.title`, no Browser `guide.description`, and no browser artwork card. Browser English copy does exist at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49` (`Browser`, `Browse web pages`), so missing copy is not the cause. The More-tools overflow cannot supply it in GPUI either: `main.rs:16535` remains `let menu_entries: [SidebarMenuEntry<'_>; 0] = [];`.

## Oracle versus candidate references

### Required order and content

Oracle:

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens all guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20; English copy `New terminal` / `Run commands in the Session workspace` at `packages/client/ui-sidebar-terminal/src/client/locales.ts:36-37`.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first, then the More-tools menu/card.
- Oracle English copy: Browser/Browse web pages at `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`; Workspace files copy at `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`; More tools at `packages/client/ui-sidebar-right/src/client/locales.ts:92`.
- `packages/client/ui-sidebar-terminal/src/client/TerminalGuide.tsx:35-91` shows that the terminal provider custom card does intentionally include a shell menu beside the title and a live `terminal.new` shortcut at the right, so the candidate terminal chevron/shortcut pattern itself is not a defect.

Candidate:

- Workspace files card construction at `rust/apps/dsh-gpui/src/main.rs:16390-16447`.
- New terminal card construction immediately after it at `main.rs:16449-16481`, including the shell selector and `⌃` + backquote shortcut consistent with oracle `terminal.new` desktop defaults (`packages/client/ui-sidebar-terminal/src/client/index.ts:56-64`).
- More-tools card construction immediately after New terminal at `main.rs:16482-16604`.
- No Browser card is constructed between them.

### Geometry

Passing rows:

- Card width 380, max-width full, min-height 56, horizontal padding 20, vertical padding 14, gap 14, border 0.5, radius XL, layer background, and fixed 26px icon box match oracle (`GuideBody.module.css:41-84`; candidate `main.rs:16392-16420`, `16451-16477`, `16483-16515`).
- Column gap 14, horizontal padding 24, vertical padding 14, vertical scrolling, 56px hero, 16px hero margin, and trailing collapsible 10% lift match oracle (`GuideBody.module.css:4-39`; candidate `main.rs:16174-16193`, `16605-16608`).

Failing geometry/content-affecting rows:

- Missing Browser removes an ordered described card and its 14px gap, shifting the centered chain relative to oracle.
- Oracle requires `justify-content: safe center` (`GuideBody.module.css:9-20`, especially line 16); candidate uses plain `.justify_center()` at `main.rs:16179`, so overflow can clip the top instead of falling back to start alignment.

The machine-readable row matrix is `pass-fail-matrix.json`; exact numbered source is `candidate-numbered-excerpts.txt` and `oracle-numbered-excerpts.txt`.

## Runtime confirmation

Runtime freshness/serialization:

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`, candidate `71192adb8480ad4c6102f808a241edc620829e61`, built at `2026-11-29T13:05:31.842708+00:00`.
- Verified before launch at `2026-11-29T13:06:30Z`; both sha256 and size matched exactly:
  - `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60550000.
  - `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60595824.
- Runtime lock `/tmp/dsh56-runtime-lock` acquired `2026-11-29T13:06:30Z`, owner `right-sidebar-start-cards-residual fleet56`, released `2026-11-29T13:07:23Z` after process termination.
- Launched `/Users/devin/dsh-fleet56-runtime/dsh-gpui` at `2026-11-29T13:06:30Z` with isolated `DSH_HOME`, instance, user-data, and workspace dirs and `DSH_DESKTOP_HOST=/Users/devin/dsh-fleet56-runtime/dsh`.
- Start-guide screenshot at `2026-11-29T13:07:20Z`.

Visual result (`runtime/11-start-guide.png`, zoom `runtime/11-cards-zoom.png`):

- Exactly three rounded card capsules are visible, vertically ordered **Workspace files → New terminal → More tools**.
- There is no fourth Browser capsule between New terminal and More tools; New terminal and More tools are directly adjacent except for the ordinary 14px guide gap.
- `runtime/11-files-chip-zoom.png` clearly shows the Workspace files chip glyphs `⌥ ⌘ P`.
- The first-run Preview Notice overlays the left side of the card column, but the capsule count, vertical order, right-side shortcut chips, and direct New-terminal→More-tools adjacency remain visible. This overlay is outside this lane's defect count.
- Clicking the lower card area and capturing `runtime/12-more-click.png` did not reveal any additional Browser card.

Runtime structured observations are in `runtime-observations.json`; raw action timing is `runtime/actions.jsonl`; binary proof is `runtime/binary-verification-at-launch.json`.

## Defect classification and reproduction

### D1 — Browser order-30 card missing — residual

Classification: **residual** from fleet45/fleet55.  
Proof: static exact-source composition plus runtime visual.

Reproduction:

1. Open a session in the GPUI desktop candidate.
2. Open/reveal the right sidebar Start tab.
3. Observe fixed cards: Workspace files, New terminal, More tools.
4. Compare oracle sorted registrations: files order 10, terminal order 20, Browser order 30, then More tools.

Expected: Browser card (`Browser` / `Browse web pages`) appears between New terminal and More tools.  
Actual: no Browser card appears or exists in the native fixed guide composition.

### D2 — Workspace files shortcut hardcoded to web binding — residual

Classification: **residual** from fleet45/fleet55.  
Proof: static exact source plus runtime chip crop.

Candidate `main.rs:16381-16385` hardcodes macOS `vec!["⌥", "⌘", "P"]` and renders it at `main.rs:16446`. Candidate package-owned shortcut defaults at `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-54` say desktop macOS `KeyP` with only `primary` — rendered as `⌘P`; only web macOS uses primary+alt. Oracle `packages/client/ui-sidebar-files/src/client/index.ts:130-140` agrees.

Expected runtime chip on desktop macOS: `⌘P`.  
Actual runtime chip: `⌥ ⌘ P` (`runtime/11-files-chip-zoom.png`).

### D3 — unsafe overflow centering — residual

Classification: **residual** from fleet45/fleet55.  
Proof: static exact source.

Oracle `GuideBody.module.css:16` requires `justify-content: safe center`. Candidate `main.rs:16179` uses `.justify_center()` and the composition contains no safe-centering substitute. In an overflowing narrow/short pane, top content can be clipped instead of starting at the scrollable top.

### D4 — existing Files/Browser page reveal leaves guide open — residual

Classification: **residual** from fleet45/fleet55.  
Proof: static control flow.

Candidate `main.rs:13904-13908` returns immediately when the requested page already exists, after selecting/revealing it. The guide-close logic is later at `main.rs:13921-13926` and is bypassed. Oracle `GuideBody.tsx:138-142` opens/replaces and then closes the guide unconditionally; the sidebar README also states that custom cards must close after reveal because reveal otherwise leaves the guide open.

Reproduction outline:

1. Open a session and ensure a Files or Browser content page already exists in the same dock while the Start guide is also open.
2. Activate the corresponding guide card.
3. Expected oracle behavior: existing page is revealed and Start closes.
4. Candidate control flow: existing-page branch returns before closing Start, so the guide remains open.

## Artifact index

- `result.json` — lane verdict and machine-readable defects.
- `static-analysis.json` — exact immutable-source facts, region hashes, geometry facts.
- `pass-fail-matrix.json` — row-level oracle/candidate matrix including runtime freshness and visual rows.
- `runtime-observations.json` — structured visual/runtime timing result.
- `candidate-numbered-excerpts.txt` — exact candidate excerpts with line numbers.
- `oracle-numbered-excerpts.txt` — oracle excerpts with line numbers.
- `oracle-terminal-guide-excerpts.txt` — oracle terminal custom card, live shortcut registration, and card CSS excerpts.
- `candidate-browser-locale.txt` — candidate Browser locale copy proof.
- `candidate-files-shortcut-defaults.txt` — candidate package-owned shortcut defaults proof.
- `guide-fleet45-diff.txt` — mechanical fleet45-to-candidate guide diff.
- `runtime/` — screenshots, crop proofs, binary verification, action log, stdout/stderr.
- `commands.txt` — exact command/harness actions.
- `artifact-hashes.json` — sha256/byte manifest of lane artifacts.

No product source was edited, no commit/push/PR was made, no branch was switched, and no binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts. Isolated runtime home/instance/user-data/workspace directories were removed by the runtime harness; only screenshots/logs/JSON/small scripts/excerpts remain.
