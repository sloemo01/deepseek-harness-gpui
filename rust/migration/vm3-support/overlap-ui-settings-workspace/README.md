# Overlap reconciliation: UI settings/workspace

Read-only audit of `origin/devin/lane-ui-settings-workspace` against the support scopes that were carved out of the original `ui-settings-workspace` lane. Generated evidence lives in `overlap-report.json`, `overlap-files.csv`, and `locale-key-mismatches.csv`; regenerate with:

```sh
python3 validate_overlap.py
```

No implementation files, manifests, ownership files, git refs, or TypeScript oracle files were modified. No Rust compilation was run.

## Verified snapshot facts

- Lane ref inspected: `origin/devin/lane-ui-settings-workspace` at `e0b41936985e761ecd6a4eef90610ef5ea2749b5` (`2026-11-27T18:50:38-08:00`).
- Base ref inspected: `origin/gpui-rust-rewrite` at `11b690809265bc02b50f6e292a51bba4e64243bd` (`Expand shared support lane assignments`).
- The lane merge-base is `523892642c4e59f0cf62cba89a390bd59cd19aed`, before commits `4d87e74d` and `11b69080` created/expanded shared support assignments.
- The copied ownership report is stale with respect to the lane tip: it records lane head `bace48d58661a1bb47728cc4aa91910eb13d51aa`, while the visible lane ref is four commits later at `e0b41936`. Consequently the report's “3 visible overlap files” undercounts the current branch.
- At the current lane tip there are **42 changed client Rust files**:
  - 23 files in scopes retained by `ui-settings-workspace`;
  - **15 files in 7 scopes reassigned to support lanes** (the overlap below);
  - 4 files in completed-baseline scopes `ui-file-drag/src/units/u168a` and `ui-sidebar/src/units/u168a`, an adjacent reconciliation risk outside this lane's main question.
- All seven overlapping `mod.rs` files were only three-line migration placeholders at the base. All overlapping `locales.rs` files and `ui-settings-general/.../stores.rs` are lane additions.
- The ownership snapshot reports all four relevant support lanes (`vm1-ui-schedule-plugin-manager`, `vm1-ui-settings-models-account`, `vm1-ui-sidebars`, `vm1-ui-workspace-document`) as running with `changed_file_count: 0` at base commit `11b69080`. Their sparse worktrees are not present on this VM and their local branches are not visible here, so there is no support implementation body available to diff directly.

## Exact overlapping files

| Support owner | Scope | Lane files |
|---|---|---|
| `vm1-ui-settings-models-account` | `rust/crates/client/ui-settings-general/src/units/u158a` | `locales.rs` (A), `mod.rs` (M), `stores.rs` (A) |
| `vm1-ui-workspace-document` | `rust/crates/client/ui-workspace/src/units/u163a` | `locales.rs` (A), `mod.rs` (M) |
| `vm1-ui-workspace-document` | `rust/crates/client/ui-sidebar-documentpreview/src/units/u164a` | `locales.rs` (A), `mod.rs` (M) |
| `vm1-ui-sidebars` | `rust/crates/client/ui-sidebar-right/src/units/u161a` | `locales.rs` (A), `mod.rs` (M) |
| `vm1-ui-sidebars` | `rust/crates/client/ui-sidebar-files/src/units/u162a` | `locales.rs` (A), `mod.rs` (M) |
| `vm1-ui-sidebars` | `rust/crates/client/ui-sidebar-browser/src/units/u169b` | `locales.rs` (A), `mod.rs` (M) |
| `vm1-ui-sidebars` | `rust/crates/client/ui-sidebar-terminal/src/units/u168c` | `locales.rs` (A), `mod.rs` (M) |

The other reassigned scopes have no visible lane diff: `ui-plugin-manager/u151a`, `ui-schedule/u148a`, `ui-settings-account/u152a`, and `ui-settings-models/u150a`.

Introduction commits:

- `bace48d5` introduced the 3 `ui-settings-general/u158a` overlap files.
- `2de9e7f8` introduced the 2 `ui-workspace/u163a` overlap files plus the 4 files in `ui-sidebar-right/u161a` and `ui-sidebar-files/u162a`.
- `4092fc42` introduced the 2 `ui-sidebar-documentpreview/u164a` overlap files plus the 4 files in `ui-sidebar-browser/u169b` and `ui-sidebar-terminal/u168c`; its subject explicitly says “pre-split terminal/browser/document-preview UI”.

## Locale and immediate correctness findings

`locale-key-mismatches.csv` contains **23 missing-key lookup sites covering 21 unique keys**:

- **6 keys panic in Settings** because `copy()` is `locales::lookup(...).expect(...)` at `rust/crates/client/ui-settings-general/src/units/u158a/mod.rs:44-47`:
  - `developerTools.label` at line 488 is unconditional in `render_general_section`, so the General section cannot render successfully as written. The oracle key is `developerTools.title` (`packages/client/ui-settings-general/src/client/locales.ts:55-57`).
  - `desktopChannel.stable`, `desktopChannel.nightly`, `desktopChannel.label`, `version.label`, and `hostRelease.body` are also absent; corresponding oracle spellings are dotted keys such as `desktop.channel.stable`, `desktop.channel.title`, `general.currentVersion`, and `hostRelease.description`.
- **15 unique keys silently become empty strings** in other overlapping modules because their local `t()` uses `.unwrap_or("")`, including `addWorkspace`, `empty.title`, `sectionTitle`, `picker.placeholder`, `session.archiveConfirmTitle`, `control.take`, `control.release`, `navigator.toggle`, `expand`, `guide.title`, and the `status.*` terminal keys.
- Locale dictionary key-set copying is otherwise complete for Settings (65/65), Workspace (130/130), Browser (26/26), Files (53/53), Right sidebar (38/38), and Terminal (33/33). This is a key-set comparison only, not a value-by-value translation equivalence proof.
- Document preview is different: the lane has only the 22 root keys. The oracle package also has eight specialized feature dictionaries (`code`, `excel`, `html`, `image`, `markdown`, `office`, `pdf`, `zoom`); their union contributes 42 key names absent from the lane file. See `overlap-report.json` for the per-file counts.

## Divergent behavior and completeness by scope

Non-locale Rust LOC is shown only as a size signal, not as a completeness metric.

| Scope | Non-locale lane LOC / oracle TS LOC | Verified comparison |
|---|---:|---|
| `ui-settings-general/u158a` | 1106 / 2645 | Highest salvage value, but not directly mergeable. The lane implements trigger/modal/section/prompt renderers and local state machines (`mod.rs:92-681`, `stores.rs:6-320`). The oracle additionally wires slots, desktop update/channel bridges, settings-document synchronization, shortcut registration, onboarding, and overlay registration (`packages/client/ui-settings-general/src/client/index.ts:78-288`, `SettingsRoot.tsx:59-281`). The lane channel row is two pills (`mod.rs:506-568`), not the oracle's menu/error/toast behavior (`DesktopChannelRow.tsx:18-86`). The lane release prompt omits the service/page transition grid (`HostReleasePrompt.tsx:60-89`). |
| `ui-workspace/u163a` | 840 / 8349 | Very incomplete. The lane has a simple workspace-grouped pinned/recent list (`mod.rs:119-145`) and static browser/picker/dialog renderers (`mod.rs:191-756`). The oracle has workspace/tree/flat grouping, manual ordering, three-state archive filtering, pending statuses, search indexing/results, drag state, menus, workspace dialogs, and shortcuts (`tree.ts:176-646`, `stores.ts:17-133`, `rows/WorkspaceBrowser.tsx:142-906`, `rows/WorkspaceDialogs.tsx:10-133`, `shortcuts.ts:32-146`). The lane archive dialog omits active-work details implemented at `session-actions/ArchiveSession.tsx:114-141`. |
| `ui-sidebar-documentpreview/u164a` | 328 / 7504 | Skeleton only. The lane is one extension-sniffing generic text/state renderer (`mod.rs:29-66,106-296`), caps text at 500 lines (`mod.rs:267-287`), hardcodes English `Preview`/`Source` (`mod.rs:139-143`), and has no real specialized bodies. The oracle has a document registry plus text paging/store, Markdown, HTML, image, PDF, Excel, Office, zoom, and cache implementations (`document/registry.ts:9-133`, `TextPreview.tsx:67-450`, `store.ts:27-268`, `pdf/pdf.tsx:45`, `excel/excel.tsx:21`, `office/cache.ts:34`, `zoom/ZoomViewport.tsx:55`). |
| `ui-sidebar-right/u161a` | 920 / 5220 | Partial state model, incomplete product behavior. The lane implements simple glob matching, registration, open/close/split operations (`mod.rs:86-211,226-466`), but floating panes are only fields with no operations (`mod.rs:234-252,454-464`). The oracle includes canOpen-aware claims, controller adoption, float/replacement placement, close handlers, focus continuity, flash, persistence, shortcuts, inventory/domain, and guide pins (`tab-registry.ts:229-414`, `service.ts:93-240`, `stores.ts:325-523`, `persistence.ts:77-100`, `focus.ts:73-137`, `shortcuts.ts:17-100`). |
| `ui-sidebar-files/u162a` | 675 / 4748 | Skeleton. The lane has one in-memory tree, simple result rows, and preference toggles (`mod.rs:95-218,253-591`). It never renders a search input; it only reacts if `state.search.query` is already nonempty (`mod.rs:461-508`). It hardcodes `.gitignore` and `Hidden files` labels (`mod.rs:346-413`). The oracle has multi-pane state, remote list/watch/search faces, file type/openability logic, navigator geometry, keyboard navigation, editable search rules, and match highlighting (`store.ts:210-478`, `face.ts`, `FileNavigator.tsx:100-431`, `FileTree.tsx:160-318`, `search-workspace.ts:65-67`, `search-tree.ts:34-74`). |
| `ui-sidebar-browser/u169b` | 287 / 2066 | Placeholder. The lane renders navigation controls and a static icon/resolution stage (`mod.rs:81-264`) but no editable URL flow or real browser surface. It invents an `interactive_control` takeover toggle (`mod.rs:35-79,206-233`) not present in the oracle browser surface. The oracle owns URL validation, bounded history, controller state, iframe/Electron presentation, restore, sandbox controls, and load errors (`browser/url.ts:25-45`, `browser/BrowserNavigation.ts:12-143`, `browser/BrowserController.ts:32-267`, `view/BrowserBody.tsx:47-133`, `electron/ElectronWebViewImpl.ts:17-271`). |
| `ui-sidebar-terminal/u168c` | 306 / 1056 | Placeholder/plain-text projection. The lane stores ANSI-stripped lines and renders only the last 200 (`mod.rs:21,66-84,249-266`), with no terminal emulator, input path, fit/resize integration, cursor/theme adapter, shell creation/recovery/cleanup, or `webTerminals` lifecycle. The oracle uses xterm screen integration and lifecycle registration (`terminal.tsx:24-200`, `terminal-theme.ts:9-104`, `terminal-cursor.ts:13-61`, `index.ts:24-172`). |

## Inference (not verified fact)

- The overlap appears to be a race with the ownership split rather than an intentional ownership violation: the lane merge-base predates the assignment commits, the first workspace/sidebar overlap commit occurred less than a minute before `4d87e74d`, and the later commit subject says “pre-split”. This is an inference from timestamps and commit text, not direct evidence of author intent.
- The LOC ratios strongly suggest skeletal implementations, but the decisive evidence is the behavioral comparison above; line count alone must not be used as the rejection criterion.

## Merge/reconciliation guidance

1. **Do not merge or cherry-pick the lane branch wholesale.** A wholesale merge imports all 15 support-owned overlaps and the 4 completed-baseline modifications.
2. **Path-filter the lane integration to the 23 files in scopes retained by `ui-settings-workspace`.** Treat the 4 completed-baseline files as a separate review decision because the ownership map marks those scopes `completed_baseline` / “do not reassign”.
3. **Support-owner implementation wins by default in the 7 reassigned scopes.** If support owners later produce implementations, do not textually blend them with the lane versions: base `mod.rs` files were placeholders and lane `locales.rs` files are additions, so Git conflicts would be add/add or near-total replacement conflicts rather than meaningful line-level merges.
4. **Use lane overlap files only as reference material unless the scope owner explicitly adopts them.** Suggested salvage order:
   - `ui-settings-general/u158a`: locale dictionary and parts of `stores.rs` are useful references, but fix the six panic keys and rebuild slot/service integration before any adoption.
   - `ui-workspace/u163a`, sidebar Files/Right/Browser/Terminal: locale dictionaries have complete key sets and may be reusable after owner review; `mod.rs` behavior should be rewritten against the oracle rather than merged as-is.
   - `ui-sidebar-documentpreview/u164a`: root locale entries may be useful, but the renderer is a small skeleton and the specialized feature dictionaries are absent.
5. **If a support owner adopts any lane fragment, first add a static locale-use check.** The current branch's own tests iterate dictionary keys but never assert that keys referenced by render code exist; that is why 21 unique missing keys survived.
6. **After reconciliation, run focused validation in the owning lanes** (not performed here due to the shared-VM constraint): compile/check only the affected crates, run unit tests in those scopes, and perform a visual/behavior parity pass against the TypeScript oracle paths cited above.

## Artifact guide

- `validate_overlap.py` — read-only regenerator; syntax-checked with `python3 -m py_compile` and executed successfully.
- `overlap-report.json` — full machine-readable refs, ownership classification, exact files, symbols/tests, locale comparisons, support-lane snapshot state, and curated evidence matrix.
- `overlap-files.csv` — exact 15 overlapping files with status, owner, line counts, numstat, and introducing commit.
- `locale-key-mismatches.csv` — exact missing-key lookup sites with line number, extraction method, and fallback consequence.
