# fleet60 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `d6e23593aa48c69ef4e823a842eaddb61d2ad200` (`docs: readme progress — fusion wave-2 (ask-question, permissions, think rows)`, commit date `2026-11-29T07:16:08-08:00`).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; the oracle files used here were clean at inspection time.  
Immediate prior complete baseline: fleet58 candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`.

## Verdict

**FAIL — exact order and basic English copy are correct and Browser remains present, but five exact content/geometry/control defects remain.**

At exact candidate `d6e23593`, the Start-card source order is correct:

1. **Workspace files** — `guide-entry-files-workspace`, `rust/apps/dsh-gpui/src/main.rs:16585`
2. **New terminal** — `terminal-guide-entry`, `main.rs:16644`
3. **Browser** — `guide-entry-browser`, `main.rs:16680`
4. **More tools** — `guide-entry-more-tools`, `main.rs:16730`

That matches the oracle's sorted registration order: files order 10 (`packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`), terminal order 20 (`packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`), Browser order 30 (`packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`), then More after visible entries (`packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:147-173`). The oracle accessibility expectation confirms the same visible order at `apps/web/tests/expected/shortcuts-panels/guide-close.expected.md:6-10`.

The exact-candidate runtime crop `screenshots/crosslane-right-sidebar-panels-01b-guide-cards-zoom.png` visually corroborates the same order and copy, the incorrect three-part Workspace-files shortcut chip, and the Browser card's missing shortcut chip. That is sibling-lane runtime corroboration, not this lane's own launch; provenance is explicit below.

## Exact oracle comparison

Static facts were extracted only with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path`; the mutable parent checkout was not used for candidate facts. Machine facts and region hashes are in `static-analysis.json`; exact numbered source is in `candidate-numbered-excerpts.txt`; oracle line-numbered source is in `oracle-numbered-excerpts.txt`.

### Passing exact scope

- Card order: Workspace files → New terminal → Browser → More tools.
- English copy is exact for all four cards:
  - Workspace files / `Browse files in this session's workspace` — candidate `rust/crates/client/ui-sidebar-files/src/units/u162a/locales.rs:91-95`, oracle `packages/client/ui-sidebar-files/src/client/locales.ts:85-86`.
  - New terminal / `Run commands in the Session workspace` — candidate `rust/crates/client/ui-sidebar-terminal/src/units/u168c/locales.rs:60-62`, oracle `packages/client/ui-sidebar-terminal/src/client/locales.ts:36-37`.
  - Browser / `Browse web pages` — candidate `rust/crates/client/ui-sidebar-browser/src/units/u169b/locales.rs:48-49`, oracle `packages/client/ui-sidebar-browser/src/client/locales.ts:37-38`.
  - More tools — candidate `rust/crates/client/ui-sidebar-right/src/units/u161a/locales.rs:92`, oracle `packages/client/ui-sidebar-right/src/client/locales.ts:92`.
- Browser is inserted between terminal and More and calls localized `guide.title` at `main.rs:16712` and `guide.description` at `main.rs:16720-16724`.
- Ordinary card numerics match for all four cards: width 380, max-width full, min-height 56, padding 14/20, gap 14, border 0.5, XL radius, layer background, 26px described artwork, title 14px/19.6, description 11px/15.4. Oracle numerics are `GuideBody.module.css:41-84` and `89-115`; candidate lines are in `candidate-numbered-excerpts.txt` and `pass-fail-matrix.json`.
- Guide column numerics match except centering: gap 14, padding 14/24, vertical scrolling, 56px hero, 16px hero bottom margin, and trailing collapsible 10% lift (`main.rs:16367-16385`, `16852`).
- The empty rightbar More-menu entry projection remains intentionally empty in the oracle design: rightbar filters entries out, leaving Browse/Create rows. Candidate's zero-length entries block is byte-identical to fleet45-fleet58 (`static-analysis.json`, region `more_menu_empty_entries`).

### Fleet58-to-candidate scoped change control

The scoped central commits since fleet58 are only `2157b8122 Scope native Browser storage to its workspace` and `bb963a812 Match responsive Appearance cards to the oracle` (`fleet58-to-candidate-scoped-commits.txt`). For this lane's exact regions:

- `guide_composition`: byte-identical hash to fleet58 (`92299c4c...`), only line-shifted.
- `browser_card`: byte-identical hash to fleet58 (`5161e67a...`), only line-shifted.
- `open_dock_page`: byte-identical hash to fleet58 (`6609c6a8...`), only line-shifted.
- `open_browser_page` extraction hash changed only because the extraction boundary includes the new workspace-storage helper inserted after the unchanged `open_browser_page` body; see `open-browser-fleet58-to-candidate-region.diff` and `fleet58-region-comparison.json`.

Thus the post-fleet58 permission/runtime-context, Browser storage, provider-model, terminal ownership/settings, time-context, Account indicator, Appearance-card, workspace-review, login-shell, and docs claims did **not** repair the exact Start-guide defects in scope.

## Defects

### D1 — Workspace files shortcut chip remains hardcoded to the web macOS binding — **residual**

Candidate `main.rs:16575-16577` hardcodes macOS `vec!["⌥", "⌘", "P"]` and non-macOS `vec!["Ctrl", "Alt", "P"]`; the chip is rendered at `main.rs:16639`. The candidate does not use a live shortcut catalog (`static-analysis.json`).

Oracle `packages/client/ui-sidebar-files/src/client/index.ts:132-138` binds desktop macOS `workspace.files` as `KeyP` with only `primary` (⌘P); only web macOS uses primary+alt. `GuideBody.tsx:133,156,90` reads the live shortcut catalog and renders its effective keys. The candidate's own package metadata agrees with the oracle: `rust/crates/client/ui-sidebar-files/src/units/u162b/plugin.rs:46-54` says desktop macOS `KeyP` + `primary`, while web macOS is `primary`+`alt` at lines 70-74.

Expected desktop-macOS visible chip: **⌘P**.  
Candidate visible chip: **⌥ ⌘ P**.  
Reproduction: open a session's right-sidebar Start tab and inspect the Workspace files card. The exact-candidate cross-lane runtime crop visibly shows the three-part chip.

### D2 — Guide overflow centering is unsafe — **residual**

Oracle `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:16` requires `justify-content: safe center`; lines 4-8 explain that overflowing content must start at the scrollable top. Candidate `main.rs:16367-16377` uses plain `.justify_center()` at line 16372 and has no safe-centering substitute.

In a short/narrow pane where the cards overflow, the centered column can clip its top rather than fall back to start alignment. This is an exact overflow-geometry mismatch.

### D3 — Revealing an existing Files page still returns before closing the Start guide — **residual, narrowed to Files/deduped pages**

Candidate `main.rs:13972-14003` finds an existing page, selects/reveals it, expands the sidebar, and returns at line 13984. The guide-close path is later at `main.rs:13997-13999` and is bypassed. `open_dock_page` is byte-identical to fleet58 and earlier baselines (`static-analysis.json`, region hash `6609c6a8ddbc8894716e7f87234082d849dfdf83c3c2ff358b75412a50c6c495`).

Oracle `GuideBody.tsx:138-142` states the behavior explicitly: a new page replaces the guide; a page already in its pane is revealed, **and the guide then closes itself**. The code calls `openTab(... replaceTab: true)` and then `close()` unconditionally.

Reproduction outline:

1. In one session, open a Files page and keep/reopen the Start guide in the same dock.
2. Activate the Workspace files card.
3. Expected: existing Files page is revealed and Start closes.
4. Candidate: existing-page branch returns before closing Start, so the Start tab remains in the strip.

The Browser portion of the older broad defect is not the same control flow: candidate `open_browser_page` at `main.rs:14011-14027` creates a Browser content page and closes the guide at lines 14023-14025; Browser is also a `multiple: true` oracle type. D3 therefore remains for Files/deduped pages, not as proof of a Browser-specific residual.

### D4 — Browser card lacks the required effective shortcut chip — **residual from fleet58 partial Browser-card implementation**

Oracle Browser registration carries `commandId: 'browser.new'` at `packages/client/ui-sidebar-browser/src/client/definition.tsx:23`. Oracle `GuideBody.tsx:90` renders `ShortcutKeys` for any entry whose command has keys. Oracle desktop macOS `browser.new` defaults to `KeyT` with `primary` at `packages/client/ui-sidebar-browser/src/client/index.ts:49-54`, so the card should show **⌘T** inline in this native desktop context.

Candidate Browser card `main.rs:16678-16727` contains artwork, title, and description but no `render_shortcut_keys` call; `static-analysis.json` confirms `candidate_card_has_render_shortcut_keys: false`. The candidate also has no Browser keybinding (`native_app_keybinding_lines.browser_keybinding_present: false`). The exact-candidate cross-lane runtime crop visibly corroborates the missing right-side chip on the Browser card.

Expected Browser card content: title, description, artwork, and effective **⌘T** shortcut chip.  
Actual: no shortcut chip.

### D5 — Browser text column lacks oracle `flex: 1` geometry — **residual from fleet58 partial Browser-card implementation**

Oracle `.entryText` is `display: flex; flex: 1; flex-direction: column; gap: 3px; min-width: 0` at `GuideBody.module.css:91-97`. Files and terminal candidate cards reproduce `.flex_1()`. The Browser card's text column at `main.rs:16701-16706` is only `.flex().flex_col().min_w_0().gap(px(3.0))`; it omits `.flex_1()`.

For short English text this is mostly hidden by left alignment, but it is not exact geometry: narrow panes and longer localized strings do not get the oracle's constrained flexible text column and ellipsis behavior. This is a mechanical exact-layout mismatch, not hand-waved similarity.

## Fleet45/fleet58 classification summary

| item | classification at d6e23593 | evidence |
|---|---|---|
| Browser card absent | **fixed since fleet58 and still fixed for presence/order/basic copy** | Browser present at `main.rs:16680`, ordered before More; exact localized copy wired |
| Workspace files shortcut wrong | **residual** | `main.rs:16575-16577`, `16639` |
| Unsafe overflow centering | **residual** | `main.rs:16372`; oracle CSS line 16 |
| Existing page reveal leaves guide open | **residual for Files/deduped pages; Browser path changed in fleet58** | `main.rs:13980-13984` returns before `13997-13999` |
| Browser shortcut chip absent | **residual from fleet58 partial implementation** | no shortcut renderer in `main.rs:16678-16727` |
| Browser text flex geometry wrong | **residual from fleet58 partial implementation** | no `.flex_1()` at `main.rs:16701-16706` |

## Runtime freshness and serialization

The fleet60 manifest was present, exact, and fresh:

- `/Users/devin/dsh-fleet60-runtime/build-manifest.json` candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, built `2026-11-29T15:20:18.665153+00:00`.
- This lane verified both binary hashes at `2026-11-29T15:22:36Z` (`logs/binary-verification.json`):
  - `dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, size 62089168.
  - `dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, size 60899936.

Own GUI runtime measurement was **blocked before launch by fleet runtime serialization**, then abandoned after exact-candidate sibling runtime evidence became available:

- Waiter started `2026-11-29T15:22:36Z` and never acquired `/tmp/dsh60-runtime-lock` (`runtime-observations.json`).
- Observed queued owners included `workspace-relaunch-autoselect-rpc`, `stop-click-cancel-residual`, `hero-session-list-visual`, `double-escape-cancel-residual`, `runtime-smoke-version-preview`, `right-sidebar-panels-residual`, and `plugin-install-activate-residual`.
- This lane never launched `dsh`/`dsh-gpui`, never drove the GUI, never stole the lock, terminated its waiter at `2026-11-29T15:29:32Z`, and removed `/tmp/dsh60-right-sidebar-start-cards-runtime`.

Cross-lane exact-candidate runtime corroboration:

- Sibling lane `right-sidebar-panels-residual` acquired the fleet outer lock `/tmp/dsh60-runtime-lock` at `2026-11-29T15:26:26Z`, launched exact verified `dsh-gpui` at `2026-11-29T15:26:26Z`, reached backend ready at `2026-11-29T15:26:49Z`, captured `01b-guide-cards-zoom.png` at `2026-11-29T15:27:09Z`, finished the screenshot inner runtime at `2026-11-29T15:27:38Z`, released the outer lock at `2026-11-29T15:28:29Z`, exited 0, and removed runtime state.
- The copied screenshots are `screenshots/crosslane-right-sidebar-panels-01a-start-guide-right576.png` and `screenshots/crosslane-right-sidebar-panels-01b-guide-cards-zoom.png`; provenance and hashes are in `crosslane-runtime-provenance.json` with focused action lines in `crosslane-runtime-actions-excerpt.jsonl`.
- These screenshots are corroboration only. All pass/fail conclusions above are exact immutable-source comparisons.

## Artifact index

- `result.json` — machine verdict and defects.
- `pass-fail-matrix.json` — row-level oracle/candidate matrix.
- `static-analysis.json` — exact immutable-source facts, line numbers, region hashes, geometry booleans.
- `candidate-numbered-excerpts.txt` — exact candidate source excerpts.
- `oracle-numbered-excerpts.txt` — oracle source and expected-accessibility excerpts.
- `oracle-terminal-guide-excerpts.txt` — terminal custom-card oracle excerpts.
- `candidate-guide-copy-excerpts.txt` — exact candidate English copy.
- `candidate-browser-locale.txt`, `candidate-files-shortcut-defaults.txt`, `candidate-grep-proof.txt` — focused candidate proofs.
- `fleet58-region-comparison.json`, `open-browser-fleet58-to-candidate-region.diff` — exact fleet58-to-candidate scoped region comparison.
- `fleet58-to-candidate-scoped-commits.txt`, `fleet58-to-candidate-scoped-diffstat.txt` — scoped change evidence.
- `logs/binary-verification.json` — manifest/hash/mtime verification.
- `runtime-observations.json` — serialization-blocked own-runtime record.
- `crosslane-runtime-provenance.json`, `crosslane-runtime-actions-excerpt.jsonl`, and copied screenshots — clearly labeled sibling-lane exact-candidate runtime corroboration.
- `runtime_validate.py`, `static_validate.py`, `macgui.py`, `seed-settings.json` — small validation harness inputs/scripts.
- `commands.txt` — exact command/harness record.
- `artifact-hashes.json` — artifact hashes.

No product source was edited, no commit/push/PR was made, no branch was switched, and no binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts.
