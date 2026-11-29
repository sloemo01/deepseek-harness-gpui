# fleet50 lane right-sidebar-start-cards-residual — evidence

Candidate validated: `2af33fae601a4cfcadca2582fa313f4737286564` (direct central `gpui-rust-rewrite` snapshot).  
TypeScript/React oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Generated: `2026-11-29T08:46:58Z`.

## Verdict

**FAIL — all four fleet45 Start-card defects remain residual at exact candidate `2af33fa`.** Exact immutable candidate source still renders only **Workspace files → New terminal → More tools** in the GPUI Start guide. The render path is active: `terminal_sidebar()` invokes `terminal_pane()` at `main.rs:15127`, `15184`, and `15232`; `terminal_pane()` starts at `main.rs:15361` and owns the guide else-branch. The oracle requires **Workspace files → New terminal → Browser → More tools**. The Browser copy and tab artwork exist elsewhere in the candidate, but no Browser guide card is constructed in `rust/apps/dsh-gpui/src/main.rs`.

Central `2af33fa` did change nonbehavioral artwork construction inside the guide (`guide_artwork`/icon asset use) and added `sync_workspace_watch` to the Files click; see `fleet45-to-candidate-guide-diff.txt`. It did **not** change the card set/order, hardcoded Workspace-files shortcut chips, unsafe centering, or `open_dock_page` early return. `open_dock_page` is byte-identical to fleet45 (sha256 `7741b7ac7fd5ca489a7384482894efecfd306fdb2ce048b74f43f81af571ff0c`).

## Runtime status

Runtime is **blocked**, not failed or silently skipped: `/Users/devin/dsh-fleet50-runtime/build-manifest.json` did not exist when static validation completed at `2026-11-29T08:46:58Z` or at the final recorded poll `2026-11-29T08:49:45Z`. Per lane policy no stale fleet45/fleet48/fleet49 binary was used, no GUI process was launched, and `/tmp/dsh50-runtime-lock` was not acquired. Therefore `binary_built_at` is empty and there are no fresh screenshots. The failure verdict is nevertheless exact-source certain: the active `terminal_pane` guide construction in immutable candidate source cannot create a Browser card because no such child exists.

## Exact candidate evidence

- Guide column starts at `rust/apps/dsh-gpui/src/main.rs:16156` and uses plain `.justify_center()` at line `16161` plus `.overflow_y_scroll()` on `terminal-guide-scroll` near line `16165`.
- Card ids and source order:
  1. `guide-entry-files-workspace` at line `16374`
  2. `terminal-guide-entry` at line `16433`
  3. `guide-entry-more-tools` at line `16465`
- No `guide-entry-browser`/equivalent Browser card exists. The only nearby Browser artwork use is tab-strip icon dispatch at line `15574`; `browser_copy` is not used anywhere in `main.rs`.
- Files shortcut chips are hardcoded as `⌥/⌘/P` at line `16364` (`Ctrl/Alt/P` off macOS at line `16366`) and rendered at line `16428`.
- The app's own ToggleFiles bindings are `secondary-shift-f` at lines `21009, 21065`.
- `open_dock_page` starts at line `13878`, returns an existing page at line `13890`, and only later closes a guide at line `13904`.
- Numeric geometry for existing cards still matches the oracle: 380px width/max-full, 56px minimum, 20px horizontal/14px vertical padding, 14px gap, 0.5px border, XL radius, layer background, 26px icon box. The overall chain geometry is wrong because the Browser capsule and its 14px gap are missing.
- The 56px compass, 16px hero margin, 14px column gap, 24px horizontal/14px vertical padding, scrolling column, and collapsible 10% trailing lift are present.

## Oracle references

- `packages/client/ui-sidebar-right/src/client/tab-registry.ts:407-412` flattens guide entries and sorts by `order`.
- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files, `workspace.files`, order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: New terminal, order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser, `browser.new`, order 30.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: visible entries render first; More tools follows.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142`: picking a card opens/replaces then always closes the guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-20`: `justify-content: safe center` in the scrolling guide.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:41-84`: card and text geometry.
- `packages/client/ui-sidebar-files/src/client/index.ts:131-139`: live `workspace.files` shortcut registration; desktop macOS default primary KeyP (⌘P), web macOS primary+alt KeyP.

See `oracle-excerpts.txt`, `candidate-numbered-excerpts.txt`, and `candidate-locale-excerpts.txt` for line-numbered source excerpts.

## Defect matrix / fleet45 overlap classification

| id | classification at 2af33fa | severity | evidence | summary |
|---|---|---|---|---|
| D1-browser-card-missing | **residual** | high | exact static source; runtime blocked | Oracle order files(10), terminal(20), Browser(30), then More. Candidate order files, terminal, More; Browser absent. |
| D2-shortcut-chip-hardcoded-web-binding | **residual** | medium | exact static source; runtime blocked | Workspace files chip hardcoded `⌥⌘P` rather than live shortcut catalog; matches neither oracle desktop `⌘P` nor the app's `secondary-shift-f` binding. |
| D3-unsafe-overflow-centering | **residual** | medium | exact static control flow | Plain `.justify_center()` in scrollable guide instead of CSS `safe center`. |
| D4-existing-files-page-leaves-guide-open | **residual** | medium | exact static control flow | Existing page early return precedes guide-close path. |

No fleet45 defect is fixed, no relevant behavior became stale, and no new Start-card order/content/geometry defect was found in exact static comparison. Rows not implicated by those defects pass numerically; see `pass-fail-matrix.json`.

## Reproduction steps once a fleet50 binary exists

1. Verify `/Users/devin/dsh-fleet50-runtime/build-manifest.json` has `candidate_commit` exactly `2af33fae601a4cfcadca2582fa313f4737286564` and matching sha256/mtime for `dsh-gpui`.
2. Acquire `/tmp/dsh50-runtime-lock`, launch only that binary with isolated `DSH_HOME`, instance, user-data, and workspace state.
3. Open/select a session and press command-J to reveal the right dock.
4. Inspect Start. Expected oracle: Workspace files, New terminal, Browser, More tools. Statically determined candidate defect: Workspace files, New terminal, More tools only.
5. Observe the Workspace files trailing chip on macOS. Statically determined candidate defect: `⌥⌘P`, not live-catalog `⌘P` and not the app's own `secondary-shift-f` binding.
6. For D4, open Files once, keep that tab, return to a guide tab, and click Workspace files again; candidate control flow leaves the guide open.
7. For D3, shorten the dock below guide height; candidate uses unsafe centering rather than safe top fallback.

## Artifact index

- `result.json` — machine-readable verdict and defects.
- `pass-fail-matrix.json` — row-level pass/fail matrix.
- `static-analysis.json` — exact positions, hashes, manifest state, and mechanical facts.
- `fleet45-to-candidate-guide-diff.txt` — exact guide-segment diff from fleet45 candidate to this candidate.
- `candidate-numbered-excerpts.txt`, `candidate-locale-excerpts.txt`, `oracle-excerpts.txt` — small line-numbered source excerpts.
- `commands.txt` — command record.
- `runtime-manifest-polls.json` — manifest-absence poll timestamps; no runtime lock or GUI process was used.
- `static_validate.py` — regenerates this static evidence without touching product source.
