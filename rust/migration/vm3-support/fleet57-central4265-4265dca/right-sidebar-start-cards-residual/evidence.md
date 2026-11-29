# fleet57 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `4265dcaee0524760e053106a80a1dab890e3831f` (exact direct central `gpui-rust-rewrite` snapshot, commit time `2026-11-29T05:34:36-08:00`, subject `Expect the shipped session title projection`).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Immediate fleet56 baseline candidate: `71192adb8480ad4c6102f808a241edc620829e61`; fleet55 overlap `973e20525b92dc7cd03d9f693c4dac30531dc9eb`; fleet45 overlap `94dca89161d346718661593dcac0d0b06be36273`.

## Verdict

**FAIL — the four scoped Start-card defects remain residual at exact candidate `4265dcae`.** The immutable candidate source still composes fixed cards in exactly this order:

1. **Workspace files** (`guide-entry-files-workspace`, `rust/apps/dsh-gpui/src/main.rs:16392`)
2. **New terminal** (`terminal-guide-entry`, `main.rs:16451`)
3. **More tools** (`guide-entry-more-tools`, `main.rs:16483`)

There is still no Browser order-30 card between New terminal and More tools, even though Browser guide copy exists in the candidate. The Workspace files shortcut chip is still hardcoded to `⌥ ⌘ P` on macOS instead of the desktop shortcut-catalog default `⌘P`. The scrollable guide still uses plain `.justify_center()` rather than oracle `justify-content: safe center`. `open_dock_page` still returns early when a Files/Browser page already exists, before the guide-close path.

This is a fresh exact-candidate static validation, not copied fleet56 runtime proof. The scoped source regions are byte-identical to fleet56 candidate `71192adb`:

| region | candidate line | sha256 | vs fleet56 | vs fleet55 | vs fleet45 |
|---|---:|---|---|---|---|
| `open_dock_page` | 13896 | `6609c6a8ddbc8894716e7f87234082d849dfdf83c3c2ff358b75412a50c6c495` | identical | identical | identical |
| complete guide composition | 16174 | `387c60f642063b6981a73f07518fcca53519647330d29c2bdc9547312fcc094e` | identical | identical | different bytes, same Browser absence |
| empty More-menu entries block | 16535 | `4876ed80c56102b414b16d2884fb2b1fc5a6b5b58195bd5b163e0cbfc923975f` | identical | identical | identical |
| post-More trailing lift | 16605 | `2ec62b80ff2edcc8960f43e8651e13a53655c604240f4de1245983818817d546` | identical | identical | identical |

Additionally, `git diff --stat 71192adb..4265dcae -- rust/apps/dsh-gpui/src/main.rs rust/crates/client/ui-sidebar-files rust/crates/client/ui-sidebar-terminal rust/crates/client/ui-sidebar-browser rust/crates/client/ui-sidebar-right` is empty (`fleet56-to-candidate-scoped-diffstat.txt`). The nine post-fleet56 commits listed in `fleet56-to-candidate-commits.txt` are exactly the central changes called out by the fleet brief; none touched this lane's scoped source paths.

## Exact immutable-source comparison

Static facts were extracted only with `git show 4265dcaee0524760e053106a80a1dab890e3831f:path` from `/Users/devin/repos/deepseek-harness-gpui`; the mutable parent checkout was not used for candidate facts.

### Oracle-required order and content

Oracle references:

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens all guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, command `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20; English copy `New terminal` / `Run commands in the Session workspace` at `packages/client/ui-sidebar-terminal/src/client/locales.ts:36-37`.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, command `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first, then the More-tools menu/card.
- Oracle English copy: Workspace files at `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`; Browser/Browse web pages at `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`; More tools at `packages/client/ui-sidebar-right/src/client/locales.ts:92`.
- `packages/client/ui-sidebar-terminal/src/client/TerminalGuide.tsx:55-82` intentionally uses a custom terminal card with shell chevron/menu and live terminal shortcut; therefore that pattern in the candidate is not itself a defect.

Candidate references:

- Workspace files card construction: `rust/apps/dsh-gpui/src/main.rs:16390-16447`, using `files_copy(cx, "guide.title", ...)` at 16435 and `guide.description` at 16443.
- New terminal card immediately after it: `main.rs:16449-16481`; shell trigger/menu/title-row machinery is `main.rs:16195-16375` and its `⌃` + backquote chip is rendered at 16480.
- More-tools card immediately after New terminal: `main.rs:16482-16533`; its empty menu entries remain `let menu_entries: [SidebarMenuEntry<'_>; 0] = [];` at 16535.
- Mechanical exact-candidate grep proof is in `candidate-grep-proof.txt`; `guide-entry-browser` count is **0**.
- Browser English copy does exist at `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49` (`Browser`, `Browse web pages`), so missing localized copy is not the cause.
- Candidate exact English copy excerpts for Workspace files/New terminal/Browser/More tools are in `candidate-guide-copy-excerpts.txt`.

### Geometry and numeric comparison

Passing rows, mechanically checked in `pass-fail-matrix.json` and visible in numbered excerpts:

- Guide column: gap 14, horizontal padding 24, vertical padding 14, vertical scrolling (`main.rs:16174-16184`) matches oracle `GuideBody.module.css:9-20`.
- Hero: fixed 56×56 compass and 16px bottom margin (`main.rs:16185-16192`) matches oracle `GuideBody.module.css:30-39`.
- Existing cards: width 380, max-width full, min-height 56, padding 14px vertical / 20px horizontal, gap 14, border 0.5, XL radius, layer background, fixed 26px icon box (`main.rs:16392-16420`, `16451-16477`, `16483-16516`) match oracle `GuideBody.module.css:41-84` and terminal custom CSS `TerminalGuide.module.css:1-12`.
- Title/description typography (14px/19.6 and 11px/15.4) matches oracle 1.4 line-height behavior; see `candidate-numbered-excerpts.txt` lines around candidate source 16430-16443 and terminal card text around 16351-16373.
- Trailing collapsible 10% lift exists at `main.rs:16605`, matching oracle `GuideBody.module.css:22-28`.

Failing geometry/content-affecting rows:

- Missing Browser removes an ordered described card and its ordinary 14px gap, shifting the centered chain relative to oracle.
- Oracle requires `justify-content: safe center` (`GuideBody.module.css:16` and explanatory comment lines 4-8); candidate uses plain `.justify_center()` at `main.rs:16179`, so overflow can clip the top instead of falling back to start alignment.

## Runtime freshness and serialization record

The runtime manifest was present, fresh, and exact-candidate:

- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json`: candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built at `2026-11-29T13:44:49.602918+00:00`.
- Preflight verification at `2026-11-29T13:46:51Z` matched exactly (`binary-preflight-verification.json`):
  - `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size 60634464.
  - `dsh-gpui` sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size 60595840.

Runtime GUI measurement was **blocked before launch by fleet serialization**, not by product behavior:

- This lane's serialized runtime waiter started at `2026-11-29T13:46:12Z`.
- `/tmp/dsh57-runtime-lock` was already owned by lane `file-rwe-tools-residual` (pid 91684, acquired `2026-11-29T13:45:42.362089Z`). When checked/abandoned at `2026-11-29T13:53:04Z`, the lock was owned by lane `memory-payload-node-attribution` (pid 52060, acquired `2026-11-29T13:52:22Z`).
- This lane never acquired the lock, never launched `dsh`/`dsh-gpui`, never drove the GUI, and never used old binaries. The waiter was terminated; isolated temp dirs were removed. See `runtime-observations.json`, `runtime/actions.jsonl`, and `runtime/lock-status-at-abandon.txt`.
- Fleet56 screenshots were inspected only as baseline context and are **not** used as current proof. All pass/fail conclusions above come from exact immutable candidate source and mechanical oracle comparison.

## Defect classification and reproduction

### D1 — Browser order-30 card missing — **residual**

Classification: residual from fleet45/fleet55/fleet56.  
Proof: exact static candidate composition; no runtime contradiction because runtime was not launched.

Reproduction/control-flow proof:

1. Open a session in the GPUI desktop candidate.
2. Open/reveal the right sidebar Start tab.
3. Observe fixed cards: Workspace files, New terminal, More tools.
4. Compare oracle sorted registrations: files order 10, terminal order 20, Browser order 30, then More tools.

Expected: Browser card (`Browser` / `Browse web pages`) appears between New terminal and More tools.  
Actual in candidate source: no Browser card is constructed; the More overflow cannot supply one because `menu_entries` is an empty zero-length array at `main.rs:16535`.

### D2 — Workspace files shortcut hardcoded to web binding — **residual**

Classification: residual from fleet45/fleet55/fleet56.  
Proof: exact static candidate source.

Candidate `main.rs:16381-16385` hardcodes macOS `vec!["⌥", "⌘", "P"]`, rendered at `main.rs:16446`. Candidate package-owned shortcut defaults at `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-54` specify desktop macOS `KeyP` with only `primary`, rendered as `⌘P`; only web macOS uses primary+alt. Oracle `packages/client/ui-sidebar-files/src/client/index.ts:130-140` agrees.

Expected desktop-macOS chip: `⌘P`.  
Candidate source chip: `⌥ ⌘ P`.

### D3 — unsafe overflow centering — **residual**

Classification: residual from fleet45/fleet55/fleet56.  
Proof: exact static candidate source.

Oracle `GuideBody.module.css:16` requires `justify-content: safe center`; candidate `main.rs:16179` uses `.justify_center()` with no safe-centering substitute. In an overflowing narrow/short pane, top content can be clipped instead of starting at the scrollable top.

### D4 — existing Files/Browser page reveal leaves guide open — **residual**

Classification: residual from fleet45/fleet55/fleet56.  
Proof: exact static control flow.

Candidate `main.rs:13904-13908` returns immediately when the requested page already exists, after selecting/revealing it. Guide-close logic is later at `main.rs:13921-13926` and is bypassed. Oracle `GuideBody.tsx:138-142` opens/replaces and then closes the guide unconditionally; the nearby comment explicitly states that an already-present page is revealed and the guide then closes itself.

Reproduction outline:

1. Open a session and ensure a Files or Browser content page already exists in the same dock while the Start guide is also open.
2. Activate the corresponding guide card.
3. Expected oracle behavior: existing page is revealed and Start closes.
4. Candidate control flow: existing-page branch returns before closing Start, so the guide remains open.

## Pass/fail summary

- **Fail:** Browser order/content; Workspace-files shortcut; safe overflow centering; existing-page guide close.
- **Pass:** Workspace files/New terminal/More tools copy wiring for the cards that exist; New terminal shell-menu pattern; existing-card width/max-width/min-height/padding/gap/border/radius/icon-box numerics; guide gap/padding/scrolling/hero/trailing-lift numerics.
- **No new scoped defect found.** No scoped fix found. Runtime visual confirmation remains blocked by serialization and is not counted as a product defect.

The row-level machine matrix is `pass-fail-matrix.json`.

## Artifact index

- `result.json` — lane verdict and machine-readable defects.
- `static-analysis.json` — exact immutable-source facts, region hashes, geometry facts.
- `pass-fail-matrix.json` — row-level oracle/candidate matrix, including runtime blocked row.
- `runtime-observations.json` — runtime lock/binary freshness record; no screenshots because no launch occurred.
- `candidate-numbered-excerpts.txt` — exact candidate excerpts with line numbers.
- `oracle-numbered-excerpts.txt` — oracle excerpts with line numbers.
- `oracle-terminal-guide-excerpts.txt` — oracle terminal custom card, shortcut registration, and CSS excerpts.
- `candidate-guide-copy-excerpts.txt` — candidate English copy excerpts for all relevant cards.
- `candidate-browser-locale.txt` — candidate Browser locale copy proof.
- `candidate-files-shortcut-defaults.txt` — candidate package-owned shortcut defaults proof.
- `candidate-grep-proof.txt` — exact grep proof of card IDs, hardcoded shortcut, empty More entries, and zero Browser IDs.
- `guide-fleet45-diff.txt` — mechanical fleet45-to-candidate guide diff.
- `fleet56-to-candidate-commits.txt` — post-fleet56 central commits.
- `fleet56-to-candidate-scoped-diffstat.txt` — empty scoped diffstat proof.
- `binary-preflight-verification.json` — manifest/hash/mtime verification before any launch attempt.
- `runtime/` — serialization log only; no candidate screenshots because the lock was never acquired.
- `commands.txt` — exact command/harness actions.
- `artifact-hashes.json` — sha256/byte manifest of lane artifacts.

No product source was edited, no commit/push/PR was made, no branch was switched, and no binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts. Temporary isolated runtime directories were removed before completion.
