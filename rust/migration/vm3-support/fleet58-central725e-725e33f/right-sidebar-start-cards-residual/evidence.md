# fleet58 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `725e33f29b3c3e336fa9aade145c7de68d95701b` (`Embed WebKit in the native Browser sidebar`, commit date `2026-11-29T06:16:54-08:00`).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Immediate fleet57 baseline candidate: `4265dcaee0524760e053106a80a1dab890e3831f`.

## Verdict

**FAIL — the fleet57 Browser-card absence is fixed, but five exact content/geometry/control defects remain or appear in the new implementation.**

At exact candidate `725e33f2`, the fixed Start-card source order is now correct:

1. **Workspace files** — `guide-entry-files-workspace`, `rust/apps/dsh-gpui/src/main.rs:16536`
2. **New terminal** — `terminal-guide-entry`, `main.rs:16595`
3. **Browser** — `guide-entry-browser`, `main.rs:16631`
4. **More tools** — `guide-entry-more-tools`, `main.rs:16681`

That matches the oracle's sorted registration order: files order 10 (`packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`), terminal order 20 (`packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`), Browser order 30 (`packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`), then More after visible entries (`packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:147-173`). The oracle accessibility expectation confirms the same visible order at `apps/web/tests/expected/shortcuts-panels/guide-close.expected.md:6-10`.

The Browser card addition is real and is the central scoped change from fleet57: `guide-fleet57-diff.txt`, `fleet57-to-candidate-scoped-diffstat.txt`, and `fleet57-to-candidate-scoped-commits.txt` show commit `725e33f29 Embed WebKit in the native Browser sidebar` adding the card and native WebKit implementation. Therefore fleet57 defect **D1 Browser card missing is fixed for presence, order, title, description, and ordinary card numerics** on this macOS candidate.

However the exact implementation still fails five rows in `pass-fail-matrix.json`.

## Exact oracle comparison

Static facts were extracted only with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:path`; the mutable parent checkout was not used for candidate facts. Machine facts and region hashes are in `static-analysis.json`; exact numbered source is in `candidate-numbered-excerpts.txt`; oracle line-numbered source is in `oracle-numbered-excerpts.txt`.

### Passing exact scope

- Card order: Workspace files → New terminal → Browser → More tools.
- English copy is exact for all four cards:
  - Workspace files / `Browse files in this session's workspace` — candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:91-95`, oracle `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`.
  - New terminal / `Run commands in the Session workspace` — candidate `rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs:60-62`, oracle `packages/client/ui-sidebar-terminal/src/client/locales.ts:36-37`.
  - Browser / `Browse web pages` — candidate `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49`, oracle `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`.
  - More tools — candidate `rust/crates/client/ui-sidebar-right/src/units/u161a/locales.rs:92`, oracle `packages/client/ui-sidebar-right/src/client/locales.ts:92`.
- Browser is inserted between terminal and More and calls localized `guide.title` at `main.rs:16663` and `guide.description` at `main.rs:16671-16674`.
- Ordinary card numerics now match for all four cards: width 380, max-width full, min-height 56, padding 14/20, gap 14, border 0.5, XL radius, layer background, 26px described artwork, title 14px/19.6, description 11px/15.4. Oracle numerics are `GuideBody.module.css:41-84` and `89-115`; candidate lines are in `candidate-numbered-excerpts.txt`.
- Guide column numerics match except centering: gap 14, padding 14/24, vertical scrolling, 56px hero, 16px hero bottom margin, and trailing collapsible 10% lift (`main.rs:16318-16336`, `16803`).
- The empty rightbar More-menu entry projection is intentionally empty in the oracle design: rightbar filters entries out, leaving Browse/Create rows. Candidate's zero-length entries block is byte-identical to fleet45-fleet57 (`static-analysis.json`, region `more_menu_empty_entries`).

Cross-lane runtime corroboration: `crosslane-right-sidebar-panels-01b-guide-cards-zoom.png` visually shows the same four-card order, the incorrect three-part Workspace-files shortcut chip, and no Browser shortcut chip. Its provenance is explicit in `crosslane-runtime-provenance.json`; it is corroboration from the sibling exact-candidate runtime lane, not this lane's own launch and not the basis for the static verdict.

## Defects

### D1 — Workspace files shortcut chip remains hardcoded to the web macOS binding — **residual**

Candidate `main.rs:16525-16530` hardcodes macOS `vec!["⌥", "⌘", "P"]` and non-macOS `vec!["Ctrl", "Alt", "P"]`; the chip is rendered at `main.rs:16590`. The candidate does not use a live shortcut catalog (`static-analysis.json`).

Oracle `packages/client/ui-sidebar-files/src/client/index.ts:132-138` binds desktop macOS `workspace.files` as `KeyP` with only `primary` (⌘P); only web macOS uses primary+alt. `GuideBody.tsx:133,156,90` reads the live shortcut catalog and renders its effective keys. The candidate's own package metadata agrees with the oracle: `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-54` says desktop macOS `KeyP` + `primary`, while web macOS is `primary`+`alt` at lines 70-74.

Expected desktop-macOS visible chip: **⌘P**.  
Candidate visible chip: **⌥ ⌘ P**.  
Reproduction: open a session's right-sidebar Start tab and inspect the Workspace files card. The sibling runtime crop visibly shows the three-part chip.

### D2 — Guide overflow centering is unsafe — **residual**

Oracle `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:16` requires `justify-content: safe center`; lines 4-8 explain that overflowing content must start at the scrollable top. Candidate `main.rs:16318-16328` uses plain `.justify_center()` at line 16323 and has no safe-centering substitute.

In a short/narrow pane where the cards overflow, the centered column can clip its top rather than fall back to start alignment. This is an exact overflow-geometry mismatch.

### D3 — Revealing an existing Files page still returns before closing the Start guide — **residual, narrowed to Files/deduped pages**

Candidate `main.rs:13950-13962` finds an existing page, selects/reveals it, expands the sidebar, and returns at line 13962. The guide-close path is later at `main.rs:13975-13979` and is bypassed. `open_dock_page` is byte-identical to fleet45/fleet55/fleet56/fleet57 (`static-analysis.json`, region hash `6609c6a8ddbc8894716e7f87234082d849dfdf83c3c2ff358b75412a50c6c495`).

Oracle `GuideBody.tsx:138-142` states the behavior explicitly: a new page replaces the guide; a page already in its pane is revealed, **and the guide then closes itself**. The code calls `openTab(... replaceTab: true)` and then `close()` unconditionally.

Reproduction outline:

1. In one session, open a Files page and keep/reopen the Start guide in the same dock.
2. Activate the Workspace files card.
3. Expected: existing Files page is revealed and Start closes.
4. Candidate: existing-page branch returns before closing Start, so the Start tab remains in the strip.

The Browser portion of the older broad defect is no longer the same control flow: candidate `open_browser_page` at `main.rs:13989-14005` now creates a Browser content page and closes the guide at lines 14001-14003; Browser is also a `multiple: true` oracle type. D3 therefore remains for Files/deduped pages, not as proof of a Browser-specific residual.

### D4 — Browser card lacks the required effective shortcut chip — **new in the partial Browser-card implementation**

Oracle Browser registration carries `commandId: 'browser.new'` at `packages/client/ui-sidebar-browser/src/client/definition.tsx:23`. Oracle `GuideBody.tsx:90` renders `ShortcutKeys` for any entry whose command has keys. Oracle desktop macOS `browser.new` defaults to `KeyT` with `primary` at `packages/client/ui-sidebar-browser/src/client/index.ts:49-54`, so the card should show **⌘T** inline in this native desktop context.

Candidate Browser card `main.rs:16631-16677` contains artwork, title, and description but no `render_shortcut_keys` call; `static-analysis.json` confirms `candidate_card_has_render_shortcut_keys: false`. The candidate also has no Browser keybinding (`native_app_keybinding_lines.browser_keybinding_present: false`). The sibling runtime crop visibly corroborates the missing right-side chip on the Browser card.

Expected Browser card content: title, description, artwork, and effective **⌘T** shortcut chip.  
Actual: no shortcut chip.

### D5 — Browser text column lacks oracle `flex: 1` geometry — **new in the partial Browser-card implementation**

Oracle `.entryText` is `display: flex; flex: 1; flex-direction: column; gap: 3px; min-width: 0` at `GuideBody.module.css:91-97`. Files and terminal candidate cards reproduce `.flex_1()`. The new Browser card's text column at `main.rs:16653-16657` is only `.flex().flex_col().min_w_0().gap(px(3.0))`; it omits `.flex_1()`.

For short English text this is mostly hidden by left alignment, but it is not exact geometry: narrow panes and longer localized strings do not get the oracle's constrained flexible text column and ellipsis behavior. This is a mechanical exact-layout mismatch, not hand-waved similarity.

## Fleet45/fleet57 classification summary

| item | classification at 725e33f2 | evidence |
|---|---|---|
| Browser card absent | **fixed for presence/order/basic copy** | Browser now present at `main.rs:16631`, ordered before More; exact localized copy wired |
| Workspace files shortcut wrong | **residual** | `main.rs:16525-16530`, `16590` |
| Unsafe overflow centering | **residual** | `main.rs:16323`; oracle CSS line 16 |
| Existing page reveal leaves guide open | **residual for Files/deduped pages; Browser path changed** | `main.rs:13958-13962` returns before `13975-13979` |
| Browser shortcut chip absent | **new partial-implementation defect** | no shortcut renderer in `main.rs:16631-16677` |
| Browser text flex geometry wrong | **new partial-implementation defect** | no `.flex_1()` at `main.rs:16653-16657` |

## Runtime freshness and serialization

The fleet58 manifest was present, exact, and fresh:

- `/Users/devin/dsh-fleet58-runtime/build-manifest.json` candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built `2026-11-29T14:26:27.184922+00:00`.
- This lane verified both binary hashes at `2026-11-29T14:38:29Z` (`binary-preflight-verification.json`):
  - `dsh` sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62089632.
  - `dsh-gpui` sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60798768.

Own GUI runtime measurement was **blocked before launch by fleet runtime serialization**, then abandoned to avoid holding the fleet behind a long queue:

- Waiter started `2026-11-29T14:38:29Z` and never acquired `/tmp/dsh58-runtime-lock`.
- Observed queued owners included `memory-payload-node-attribution`, `workspace-ownership-race`, and `commands-goal-plan-permission-residual`; at abandonment the lock was owned by `bash-foreground-env-cwd` pid 57498 (`runtime-observations.json`).
- This lane never launched `dsh`/`dsh-gpui`, never drove the GUI, never stole the lock, and terminated its waiter before finalization. Isolated temp state was not created beyond the pre-launch temporary root, which the runtime script removes; no lock or candidate process remained.

The copied sibling screenshot is labeled cross-lane corroboration only. All pass/fail conclusions above are exact immutable-source comparisons.

## Artifact index

- `result.json` — machine verdict and defects.
- `pass-fail-matrix.json` — row-level oracle/candidate matrix.
- `static-analysis.json` — exact immutable-source facts, line numbers, region hashes, geometry booleans.
- `candidate-numbered-excerpts.txt` — exact candidate source excerpts.
- `oracle-numbered-excerpts.txt` — oracle source and expected-accessibility excerpts.
- `oracle-terminal-guide-excerpts.txt` — terminal custom-card oracle excerpts.
- `candidate-guide-copy-excerpts.txt` — exact candidate English copy.
- `candidate-browser-locale.txt`, `candidate-files-shortcut-defaults.txt`, `candidate-grep-proof.txt` — focused candidate proofs.
- `guide-fleet57-diff.txt` — mechanical fleet57-to-candidate guide diff.
- `fleet57-to-candidate-scoped-diffstat.txt`, `fleet57-to-candidate-scoped-commits.txt` — scoped change evidence.
- `binary-preflight-verification.json` — manifest/hash/mtime verification.
- `runtime-observations.json` — serialization-blocked runtime record.
- `crosslane-right-sidebar-panels-01b-guide-cards-zoom.png` plus `crosslane-runtime-provenance.json` — clearly labeled sibling-lane visual corroboration.
- `runtime_validate.py`, `static_validate.py`, `macgui.py`, `seed-settings.json` — small validation harness inputs/scripts.
- `commands.txt` — exact command/harness record.
- `artifact-hashes.json` — artifact hashes.

No product source was edited, no commit/push/PR was made, no branch was switched, and no binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
