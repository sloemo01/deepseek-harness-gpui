# fleet60 right-sidebar-panels-residual evidence

- Lane: `right-sidebar-panels-residual`
- Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- Fleet58 baseline treated as prior evidence only: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T15:38:30Z`
- Verdict: **FAIL**, 10 defects.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet60-runtime/build-manifest.json` candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, built at `2026-11-29T15:20:18.665153+00:00`.
- Binary verification at `2026-11-29T15:26:26Z`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).
- Outer lock `/tmp/dsh60-runtime-lock` owner/pid was written and held across primary and quick probes; see `logs/outer-lock.jsonl` and `runtime-outer-summary.json`. The log records recovery of a dead/unowned remnant before acquisition; no live lane lock was stolen.
- Primary launch `2026-11-29T15:26:26Z`, backend ready `2026-11-29T15:26:49Z`, process exit `0`, lock release `2026-11-29T15:27:38Z`.
- Quick launch `2026-11-29T15:27:38Z`, backend ready `2026-11-29T15:28:03Z`, process exit `0`, lock release `2026-11-29T15:28:29Z`.
- Window metrics: primary `{'height': 820, 'width': 1280, 'x': 160, 'y': 190}`, quick `{'height': 820, 'width': 1280, 'x': 160, 'y': 190}`. Right-sidebar width evidence: `576` CSS px.

## Runtime visual observations

- **browser_initial**: 04-browser-open-initial.png shows a Browser tab, browser toolbar, HTTP(S) placeholder, and start copy; workspace-scoped native construction did not prevent first use in this seeded workspace.
- **browser_loaded**: 04b-browser-example-after-5s.png shows tab/address example.com / https://example.com/ and real Example Domain web content inside the native right sidebar. This revalidates the real WKWebView carrier at d6e23593.
- **cmd_t**: 08-cmd-t-effect.png shows Browser plus two zsh tabs after Cmd-T; the new active zsh view is blank. Quick 13-quick-cmd-t-after-5s.png also shows two zsh tabs and a blank active viewport five seconds after Cmd-T. Cmd-T therefore still does not open Browser.
- **more_menu**: 02-more-tools-menu.png and independent unobstructed 11-quick-more-tools-menu.png show only Browse other plugins and Create your plugin. There are no Browser/terminal/custom tool entries and no pin rows.
- **shell_echo**: 07-shell-prompt-echo.png shows output RSP58_SHELL_OK and a zsh prompt after typing, but not the typed echo RSP58_SHELL_OK command line or the pre-existing initial prompt history. The inherited probe label says RSP58 even though this is the fleet60 candidate run.
- **shell_menu**: 03-shell-menu.png shows zsh checked first and bash second. That matches the oracle/default-shell-first contract on this macOS host whose login shell is zsh, and is a fleet58 ordering change fixed at this candidate.
- **start_guide**: 01-start-guide.png and independent quick 10-quick-start-guide.png show four vertically adjacent cards: Workspace files, New terminal, Browser, More tools. Browser is directly visible. The New-terminal card also exposes a shell chevron.
- **terminal_primary_blank**: 05-terminal-shortcut.png at 1.5 seconds and 06-terminal-after-owner-wait.png five seconds later are blank below the zsh tab: no loading/creating/connecting status and no prompt. Pixel metrics record zero dark pixels in the measured viewport for both.
- **terminal_quick_blank**: 12-quick-first-terminal.png correctly shows a transient Connecting... status and cursor 1.5 seconds after Ctrl-backquote. However 13-quick-cmd-t-after-5s.png remains completely blank five seconds after Cmd-T created a second zsh tab. Thus the oracle startup status path partially appears, but the shortcut-created terminal blank/baseline defect remains residual.

## Static exact-candidate comparison

- Exact candidate facts were read with `git show d6e23593aa48c69ef4e823a842eaddb61d2ad200:path`; oracle facts with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path` (`logs/commands.log`).
- `static-analysis.json` records exact mechanical checks and blob continuity. `main.rs`, Browser `view.rs`, and Browser `webkit.rs` changed since fleet58; shortcuts, terminal client/model/view, layout, and shortcut-ordering support files are byte-identical.
- Candidate Browser changes add canonical-cwd workspace keys, ungrouped-session fallback keys, session-keyed Browser stores/views, shared nonpersistent `WKWebsiteDataStore` instances per workspace key, owner-session visibility filtering, and unit tests (`main.rs:22432-22496`).
- Despite that, `main.rs:21479` still binds secondary-t/Cmd-T to `NewTerminal`, no `browser.new`/`NewBrowser` exists in the integrated shell or native shortcut registry, and `main.rs:16782` still uses a zero-length More-menu entry array.
- `main.rs:16575` still renders the visible files chip as option+command+P while the oracle desktop default is primary+KeyP; integrated keys use secondary-shift-f.
- `main.rs:16367-16376` uses plain `justify_center`, not safe center. `main.rs:16364-16852` keeps the unknown-kind fallthrough into the Start guide. `TerminalBodyView` remains absent from integrated `main.rs` even though `ui-sidebar-terminal/view.rs:239-327` implements it.
- `terminal-shell-discovery.txt` and the runtime shell menu show the candidate login-shell ordering fix: the environment default (`zsh` here) is first, then deduplicated candidates such as bash.

## Fixed / improved since fleet58

- Login/default shell ordering fixed: zsh is first/checked on this macOS host, matching oracle default-shell-first behavior.
- Browser workspace storage/session ownership largely implemented: canonical cwd keys, ungrouped session isolation, session-keyed stores/views, shared process-local nonpersistent WKWebsiteDataStore, and exact unit tests exist.
- Real Browser carrier remains fixed and revalidated with example.com content.
- Quick first terminal transiently rendered Connecting..., an improvement over the completely blank fleet58 quick first capture, but RSP60-009 remains residual.

## Defects

### RSP60-001 — Browser is guide-accessible but still has no browser.new command or Cmd-T shortcut

- Classification: **residual, narrowed/changed from fleet45**; severity **major**; fleet58 overlap `RSP58-001`, fleet45 overlap `RSP-001` / disposition **residual**.
- Finding: The macOS guide card exists and opens a working Browser page, but exact candidate source still has no browser.new/NewBrowser command or native shortcut registration. secondary-t remains NewTerminal, and runtime Cmd-T created a second zsh tab rather than Browser.
- Reproduction: Open a session and press Cmd-J; the Browser card is visible and clickable.; Press Cmd-T.; Observe another zsh terminal tab rather than a Browser tab (08-cmd-t-effect.png and 13-quick-cmd-t-after-5s.png).; Inspect exact source: no browser.new/NewBrowser exists in integrated main.rs or shortcuts.rs; secondary-t remains NewTerminal.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16680-16699 Browser guide card exists on macOS; rust/apps/dsh-gpui/src/main.rs:21479 secondary-t is NewTerminal; rust/apps/dsh-gpui/src/shortcuts.rs:239-326 no browser.new registration
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true; packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser
- Evidence: screenshots/01a-start-guide-right576.png, screenshots/04-browser-open-initial.png, screenshots/08a-cmd-t-readonly-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, excerpts/main-browser-guide-keys-layout.txt, excerpts/gpui-shortcut-registry.txt, static-analysis.json

### RSP60-003 — More tools menu still has no tool entries or pin customization rows

- Classification: **residual**; severity **major**; fleet58 overlap `RSP58-003`, fleet45 overlap `none direct; first split out as RSP54-003` / disposition **not applicable**.
- Finding: Exact integrated source still constructs a zero-length SidebarMenuEntry array. Runtime shows only Browse other plugins and Create your plugin; no registered Browser/terminal/custom entries and no pin rows appear.
- Reproduction: Open the right-sidebar Start guide.; Click More tools.; Observe only Browse other plugins and Create your plugin; compare the oracle entries/pin rows contract.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16782 menu_entries is a zero-length array; rust/apps/dsh-gpui/src/main.rs:16817-16825 menu_content receives that empty array
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-171 GuideMoreMenu receives all non-fixed entries and pinned state
- Evidence: screenshots/02a-more-menu-right576.png, screenshots/11a-quick-more-menu-right576.png, excerpts/main-browser-guide-keys-layout.txt, excerpts/oracle-numbered-excerpts.txt

### RSP60-004 — Missing-terminal recovery state remains implemented but not integrated

- Classification: **residual**; severity **major**; fleet58 overlap `RSP58-004`, fleet45 overlap `RSP-003` / disposition **residual**.
- Finding: TerminalBodyView implements the oracle missingTerminal recovery body, but integrated dsh-gpui main.rs still has no TerminalBodyView or missingTerminal reference. Missing active terminals therefore cannot reach the centered artwork/copy/New terminal recovery UI.
- Reproduction: Inspect exact candidate source: TerminalBodyView exists in ui-sidebar-terminal view.rs.; Inspect integrated main.rs: no TerminalBodyView or missingTerminal reference exists in the active terminal render chain.; A missing terminal falls through the generic terminal/issue paths rather than the oracle recovery body.
- Candidate refs: rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 implementation exists; rust/apps/dsh-gpui/src/main.rs:15950-16195 integrated terminal render path lacks it
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/New terminal action; packages/api/terminal-controller/src/client/model.ts:124-152 refresh can report missingTerminal
- Evidence: excerpts/terminal-view.txt, excerpts/main-terminal-render.txt, static-analysis.json

### RSP60-005 — Unknown sidebar tab kinds still fall through to the Start guide instead of tab.unavailable

- Classification: **residual**; severity **major**; fleet58 overlap `RSP58-005`, fleet45 overlap `RSP-004` / disposition **residual**.
- Finding: The active_tab_kind chain still uses a final else that constructs the Start guide for non-file/non-text/non-browser/terminal-missing kinds. tab.unavailable is used only in narrow text/browser unavailable branches.
- Reproduction: Inspect the active_tab_kind chain in exact main.rs.; Non-file/non-text/non-browser/terminal-missing kinds enter the final else that constructs the Start guide.; Oracle guide/body separation does not silently convert unknown kinds into Start.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16341-16364 browser branch then final else; rust/apps/dsh-gpui/src/main.rs:16364-16852 final else constructs guide
- Oracle refs: packages/client/ui-sidebar-right guide/body separation shown in oracle excerpts; unknown kinds must not silently become Start
- Evidence: excerpts/main-browser-guide-keys-layout.txt, excerpts/oracle-numbered-excerpts.txt, static-analysis.json

### RSP60-006 — Workspace-files/Browser shortcut semantics and visible chips still diverge from the oracle

- Classification: **residual**; severity **major**; fleet58 overlap `RSP58-006`, fleet45 overlap `GEO-002` / disposition **residual**.
- Finding: The visible Workspace files chip remains option+command+P, while oracle desktop workspace.files is primary+P. Integrated keys use secondary-shift-f for files and secondary-t for NewTerminal; no browser.new primary-T binding exists. Runtime Cmd-T creates zsh.
- Reproduction: Open the Start guide and inspect the Workspace files chip.; Press Cmd-T.; Observe a terminal, then inspect exact bindings: secondary-shift-f ToggleFiles and secondary-t NewTerminal.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16575 visible option+command+P chip; rust/apps/dsh-gpui/src/main.rs:21479-21480 secondary-t NewTerminal and secondary-shift-f ToggleFiles
- Oracle refs: packages/client/ui-sidebar-files/src/client/index.ts:130-139 desktop primary+KeyP; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 desktop primary+KeyT
- Evidence: screenshots/01a-start-guide-right576.png, screenshots/08a-cmd-t-readonly-right576.png, excerpts/main-browser-guide-keys-layout.txt, excerpts/oracle-numbered-excerpts.txt

### RSP60-007 — Guide vertical overflow still does not implement safe centering

- Classification: **residual**; severity **medium**; fleet58 overlap `RSP58-007`, fleet45 overlap `GEO-003` / disposition **residual**.
- Finding: Exact guide construction still uses plain justify_center. No safe-center behavior exists. Oracle CSS uses justify-content: safe center so overflowing capsules remain reachable from the top.
- Reproduction: Inspect exact guide construction.; It uses plain justify_center; no safe-center behavior exists.; Compare GuideBody.module.css safe center.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16367-16376 plain justify_center; rust/apps/dsh-gpui/src/main.rs:16852 trailing 10% spacer exists
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 14px gap, safe center, padding, trailing 10% spacer
- Evidence: excerpts/main-browser-guide-keys-layout.txt, excerpts/oracle-numbered-excerpts.txt, static-analysis.json

### RSP60-008 — Revealing an existing Files page from the guide still leaves the source guide open and deduplicates across panes

- Classification: **residual**; severity **medium**; fleet58 overlap `RSP58-008`, fleet45 overlap `GEO-004` / disposition **residual**.
- Finding: Exact open_dock_page first searches every primary/secondary/floating pane for kind files. If found it selects/reveals that existing tab and returns before the guide-close path. Oracle open() uses replaceTab and then close() for the source guide.
- Reproduction: Open a Files page in one right-dock pane.; Open a Start guide in another tab/pane.; Invoke Workspace files from the guide.; open_dock_page selects the existing files tab and returns before closing the source guide.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13972-13985 cross-pane dedupe/early return; rust/apps/dsh-gpui/src/main.rs:13986-14008 guide close only on creation path/open_files_page
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and closes the guide
- Evidence: excerpts/main-terminal-render.txt, excerpts/oracle-numbered-excerpts.txt, static-analysis.json

### RSP60-009 — Terminal baseline/startup rendering and input history remain wrong: primary and Cmd-T terminals are blank and typed input is lost

- Classification: **residual, changed/narrowed from fleet58**; severity **major**; fleet58 overlap `RSP58-009`, fleet45 overlap `TERM-001` / disposition **residual**.
- Finding: The quick first terminal now shows a transient Connecting... status at 1.5s, proving part of the oracle status path can render. However the primary terminal is blank at 1.5s and after five more seconds, the quick Cmd-T terminal remains blank five seconds later, and typing echoes only output plus a fresh zsh prompt without the typed command line or pre-existing prompt history. This violates the oracle serialized attach baseline/output contract. The inherited probe text is RSP58_SHELL_OK even though this run is fleet60/d6e23593.
- Reproduction: Primary probe: press Ctrl-backquote. At 1.5s the terminal viewport is blank; after five more seconds it is still blank with no loading/creating/connecting status or prompt.; Type echo RSP58_SHELL_OK and Enter. Output and a zsh prompt appear, but the typed command line and pre-existing prompt history do not.; Quick probe: first terminal correctly shows Connecting... at 1.5s; press Cmd-T and wait five seconds. The new second zsh viewport is blank.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:15950-16195 integrated terminal render/status path; rust/apps/dsh-gpui/src/main.rs:14440-14475 terminal fingerprint/pump; terminal-controller client/model files are byte-identical to fleet58
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:47-56 loading/creating/connecting status and read-only control; packages/api/terminal-controller/src/terminal.ts:85-121 attach returns a serialized screen baseline before output
- Evidence: screenshots/05-terminal-shortcut.png, screenshots/06a-terminal-blank-right576.png, screenshots/07a-shell-echo-right576.png, screenshots/12a-quick-first-terminal-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, runtime-observations.json, logs/runtime-actions.jsonl, logs/runtime-actions-quick.jsonl, excerpts/main-terminal-render.txt

### RSP60-010 — Multiple Browser pages are structurally possible but still not oracle-accessible as independent pages

- Classification: **residual, narrowed/changed from fleet45**; severity **medium**; fleet58 overlap `RSP58-010`, fleet45 overlap `none direct; first split out as RSP54-010` / disposition **not applicable**.
- Finding: open_browser_page creates a fresh UUID and popup plumbing can invoke it again, so the old hard dedupe remains gone. Session-keyed stores/views improve ownership at this candidate. However the only normal visible entry is the one-shot guide card; after opening Browser the guide closes, More tools is empty, and browser.new/Cmd-T does not exist. A user still has no oracle-equivalent repeatable way to open independent Browser pages.
- Reproduction: Open Browser from the guide.; Try to open a second Browser page through the command/shortcut/more-tools UI.; No browser.new/Cmd-T or populated More-tools entry exists; only internal popup plumbing can create another page.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:14011-14028 fresh UUID per invocation; rust/apps/dsh-gpui/src/main.rs:14066-14077 popup opens another Browser page; rust/apps/dsh-gpui/src/main.rs:21479 Cmd-T remains NewTerminal
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser
- Evidence: screenshots/04-browser-open-initial.png, screenshots/08a-cmd-t-readonly-right576.png, excerpts/main-browser-guide-keys-layout.txt, static-analysis.json

### RSP60-011 — Browser workspace readiness is synchronous: a pending Workspace list renders tab.unavailable instead of the oracle loading/start state

- Classification: **new at candidate Browser-storage implementation**; severity **minor**; fleet58 overlap `none; fleet58 had no workspace-scoped Browser storage key`, fleet45 overlap `none` / disposition **new**.
- Finding: Candidate browser_workspace_key returns None while the Workspace list phase is not Ready, and the integrated Browser branch then renders tab.unavailable. The oracle browserWorkspace waits asynchronously for the authoritative ready Workspace list, while Electron frame initialization keeps the Browser in its loading/start state before acquiring the guest. Runtime did not reproduce the slow-workspace edge because the seeded workspace was ready before interaction; this is an exact static oracle mismatch in the newly added storage path.
- Reproduction: Use a backend/workspace list that remains pending when a Browser tab is first shown.; Open Browser from the guide.; active_browser_workspace returns None, so the integrated branch renders tab.unavailable rather than retaining Browser body loading/start while workspace resolution waits.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:2393-2410 browser_workspace_key returns None unless phase Ready; rust/apps/dsh-gpui/src/main.rs:16341-16362 None becomes tab.unavailable; rust/apps/dsh-gpui/src/main.rs:22432-22454 candidate test explicitly expects Pending => None
- Oracle refs: packages/client/ui-sidebar-browser/src/client/electron/workspace.ts:10-32 waits for authoritative ready Workspace list; packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:145-147 frame initialization awaits workspace key before acquiring guest; packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:126-129 loading/start placeholders
- Evidence: excerpts/main-browser-guide-keys-layout.txt, excerpts/oracle-numbered-excerpts.txt, static-analysis.json

## Pass/fail matrix

| Row | Result | Check |
|---|---|---|
| BIN-001 | pass | exact manifest binary freshness |
| LOCK-001 | pass | runtime serialization and cleanup |
| GEO-001 | pass | default right-sidebar geometry at 1280px |
| GUIDE-GEOM-001 | pass | guide capsule base geometry and trailing spacer |
| SHELL-ORDER-001 | pass | shell chooser default/login shell ordering |
| BROWSER-CARRIER-001 | pass | native Browser carrier loads real HTTPS content |
| BROWSER-STORAGE-001 | pass with RSP60-011 readiness exception | workspace-scoped process-local Browser storage and session-owned views |
| TERMINAL-STATUS-001 | partial/pass | terminal transient connecting status can render |
| RSP60-001 | fail | Browser is guide-accessible but still has no browser.new command or Cmd-T shortcut |
| RSP60-003 | fail | More tools menu still has no tool entries or pin customization rows |
| RSP60-004 | fail | Missing-terminal recovery state remains implemented but not integrated |
| RSP60-005 | fail | Unknown sidebar tab kinds still fall through to the Start guide instead of tab.unavailable |
| RSP60-006 | fail | Workspace-files/Browser shortcut semantics and visible chips still diverge from the oracle |
| RSP60-007 | fail | Guide vertical overflow still does not implement safe centering |
| RSP60-008 | fail | Revealing an existing Files page from the guide still leaves the source guide open and deduplicates across panes |
| RSP60-009 | fail | Terminal baseline/startup rendering and input history remain wrong: primary and Cmd-T terminals are blank and typed input is lost |
| RSP60-010 | fail | Multiple Browser pages are structurally possible but still not oracle-accessible as independent pages |
| RSP60-011 | fail | Browser workspace readiness is synchronous: a pending Workspace list renders tab.unavailable instead of the oracle loading/start state |

## Artifact discipline

No product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only. Temporary runtime directories were removed (`runtime_state_removed=true` in both runtime summaries).
