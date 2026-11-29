# fleet58 right-sidebar-panels-residual evidence

- Lane: `right-sidebar-panels-residual`
- Candidate: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- Immediate fleet57 baseline treated as prior evidence only: `4265dcaee0524760e053106a80a1dab890e3831f`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T14:44:03Z`
- Verdict: **FAIL**, 9 residual/changed defects. The Browser guide row and native WebKit carrier are fixed enough to render a real page, but shortcut/menu/missing-state/guide/terminal defects remain; terminal five-second blanking regressed versus fleet57.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet58-runtime/build-manifest.json` candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built at `2026-11-29T14:26:27.184922+00:00`.
- Binary verification at `2026-11-29T14:35:10Z`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).
- Outer lock `/tmp/dsh58-runtime-lock` waited 220.25 seconds, then was owned by this lane across primary and quick probes. It was released at `2026-11-29T14:36:50Z`; see `logs/outer-lock.jsonl` and `runtime-outer-summary.json`. A demonstrably dead/unowned lock remnant was recovered before waiting and logged; no live lane lock was stolen.
- Primary launch `2026-11-29T14:35:10Z`, backend ready `2026-11-29T14:35:26Z`, screenshots `14:35:29`-`14:36:07Z`, process exit `0`.
- Quick launch `2026-11-29T14:36:13Z`, screenshots `14:36:36`-`14:36:45Z`, process exit `0`.
- Window metrics in both probes: x=160, y=190, width=1280, height=820. Pixel analysis in `runtime-observations.json` finds the right-panel border at x=863..864 and right window edge x=1440; the right track is exactly 576 CSS px, matching `0.45 * 1280`.

## Runtime visual observations

- **start_guide**: `01-start-guide.png` and quick `10-quick-start-guide.png` show four vertically adjacent cards: Workspace files, New terminal, Browser, More tools. This fixes the fleet57 missing Browser guide-row portion.
- **browser_initial**: `04-browser-open-initial.png` shows a Browser tab, browser toolbar, HTTP(S) placeholder, and start copy.
- **browser_loaded**: `04b-browser-example-after-5s.png` shows tab title `Example Domain`, address `https://example.com/`, and real Example Domain web content inside the native right sidebar. This is direct runtime proof that the fleet57 no-carrier defect is fixed at this candidate.
- **more_menu**: `02-more-tools-menu.png` and independent unobstructed `11-quick-more-tools-menu.png` show only Browse other plugins and Create your plugin. There are no Browser/terminal/custom tool entries and no pin rows.
- **shell_menu**: `03-shell-menu.png` shows bash checked and zsh in the shell chooser.
- **terminal_primary_blank**: `05-terminal-shortcut.png` at 1.5 seconds and `06-terminal-after-owner-wait.png` five seconds later are blank below the bash tab: no loading/creating/connecting status and no prompt. `runtime-observations.json` records zero dark pixels in the measured viewport for both.
- **shell_echo**: `07-shell-prompt-echo.png` shows output `RSP58_SHELL_OK` and a `bash-5.3` prompt after typing, but not the typed `echo RSP58_SHELL_OK` command line or the pre-existing initial prompt history.
- **cmd_t**: `08-cmd-t-effect.png` shows Browser plus two bash tabs after Cmd-T; the new active bash view is read-only with Take control. Quick `13-quick-cmd-t-after-5s.png` also shows two bash tabs and a blank active viewport five seconds after Cmd-T. Cmd-T therefore still does not open Browser.
- **terminal_quick_blank**: `12-quick-first-terminal.png` is blank at 1.5 seconds; `13-quick-cmd-t-after-5s.png` remains blank after five seconds. This is worse than fleet57, where the quick Cmd-T path painted a prompt within five seconds.

## Static exact-candidate comparison

- Exact candidate facts were read with `git show 725e33f29b3c3e336fa9aade145c7de68d95701b:path`; oracle facts with `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path` (`logs/commands.log`).
- `logs/fleet57-to-725e-relevant-block-compare.json`: `open_dock_page`, integrated terminal rendering, and shell key bindings are byte-identical to fleet57. `open_browser_page` and the Browser branch/guide changed. `shortcuts.rs`, terminal UI/controller/model, layout, and shortcut-ordering support files are byte-identical (`static-analysis.json`).
- `rust/apps/dsh-gpui/src/main.rs:16631-16678` adds the macOS Browser guide card and click path. `main.rs:13989-14006` now creates a fresh UUID Browser page and closes the source guide; `main.rs:14008-14082` attaches/synchronizes WebKit. `webkit.rs` implements real WKWebView presentation, loading, navigation events and host-alias policy.
- Despite that, `main.rs:21430` still binds secondary-t/Cmd-T to `NewTerminal`, no `browser.new` or `NewBrowser` exists in the integrated shell or native shortcut registry, and `main.rs:16733` still uses a zero-length More-menu entry array.
- `main.rs:16525-16529` still renders the visible files chip as option+command+P while the oracle desktop default is primary+KeyP; integrated keys use secondary-shift-f.
- `main.rs:16318-16328` uses plain `justify_center`, not safe center. `main.rs:16315-16805` keeps the unknown-kind fallthrough into the Start guide. `TerminalBodyView` remains absent from integrated `main.rs` even though `ui-sidebar-terminal/view.rs:239-327` implements it.

## Fixed / improved since fleet57

- **FIXED: real Browser carrier.** Runtime `example.com` rendered as a real web page in the native sidebar; static WebKit load/finish/failure and presentation plumbing exists. Fleet57 `RSP57-002` is fixed at this candidate.
- **FIXED PORTION: Browser guide access.** Browser is visible and clickable in the Start guide. The broader fleet57 accessibility defect remains residual in narrowed form because the command/shortcut path is still absent.
- **CHANGED/NARROWED: multiple Browser pages.** `open_browser_page` no longer deduplicates and popup plumbing can create another page, but no oracle-equivalent repeatable user command exists.

## Defects

### RSP58-001 — Browser is guide-accessible but still has no browser.new command or Cmd-T shortcut

- Classification: **residual, narrowed/changed from fleet57**; severity **major**; fleet57 overlap `RSP57-001`, fleet45 overlap `RSP-001`.
- Reproduction: Open a session and Cmd-J: Browser card is now visible and clickable. Press Cmd-T. Observe another bash terminal rather than a Browser tab (08-cmd-t-effect.png; quick probe 13-quick-cmd-t-after-5s.png). Inspect exact source: no browser.new/NewBrowser in integrated main or native shortcut registry; secondary-t remains NewTerminal.
- Evidence: `screenshots/01-start-guide.png`, `screenshots/04-browser-open-initial.png`, `screenshots/08-cmd-t-effect.png`, `screenshots/13-quick-cmd-t-after-5s.png`, `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/gpui-shortcut-registry.txt`, `static-analysis.json`.
- Oracle refs: packages/client/ui-sidebar-browser/src/client/index.ts:47-63 desktop primary+KeyT opens browser through browser.new; packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 guide entry uses browser.new.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16631-16678 Browser guide card exists on macOS; rust/apps/dsh-gpui/src/main.rs:21430 secondary-t is NewTerminal; rust/apps/dsh-gpui/src/shortcuts.rs:239-326 no browser.new registration.
### RSP58-003 — More tools menu still has no tool entries or pin customization rows

- Classification: **residual**; severity **major**; fleet57 overlap `RSP57-003`, fleet45 overlap `none direct; first split out as RSP54-003`.
- Reproduction: Open the right-sidebar Start guide. Click More tools. Observe only Browse other plugins and Create your plugin; no registered Browser/terminal entries and no pin rows.
- Evidence: `screenshots/02-more-tools-menu.png`, `screenshots/11-quick-more-tools-menu.png`, `screenshots/11a-quick-more-menu-right576.png`, `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/oracle-numbered-excerpts.txt`.
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:161-171 GuideMoreMenu receives all non-fixed entries and pinned state.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16733 menu_entries is a zero-length array.
### RSP58-004 — Missing-terminal recovery state remains implemented but not integrated

- Classification: **residual**; severity **major**; fleet57 overlap `RSP57-004`, fleet45 overlap `RSP-003`.
- Reproduction: Exact static inspection: TerminalBodyView implements the oracle missingTerminal recovery body. Integrated dsh-gpui main.rs has no TerminalBodyView or missingTerminal reference. A missing active terminal cannot reach that recovery UI; integrated output falls through the generic terminal/guide paths.
- Evidence: `excerpts/terminal-view.txt`, `excerpts/main-browser-guide-keys-layout.txt`, `logs/fleet57-to-725e-relevant-block-compare.json`, `static-analysis.json`.
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal renders artwork, alert copy, and New terminal action.
- Candidate refs: rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 implementation exists; rust/apps/dsh-gpui/src/main.rs:15915-16152 integrated terminal render path lacks it.
### RSP58-005 — Unknown sidebar tab kinds still fall through to the Start guide instead of tab.unavailable

- Classification: **residual**; severity **major**; fleet57 overlap `RSP57-005`, fleet45 overlap `RSP-004`.
- Reproduction: Inspect the active_tab_kind chain in exact main.rs. Non-file/non-text/non-browser/terminal-missing kinds enter the final else that constructs the Start guide. Oracle tab.unavailable is used only in narrow text/browser unavailable branches.
- Evidence: `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/oracle-numbered-excerpts.txt`, `logs/fleet57-to-725e-relevant-block-compare.json`.
- Oracle refs: packages/client/ui-sidebar-right guide/body separation shown in oracle excerpts; unknown kinds must not silently become Start.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16315-16805 final else constructs guide.
### RSP58-006 — Workspace-files/Browser shortcut semantics and visible chips still diverge from the oracle

- Classification: **residual**; severity **major**; fleet57 overlap `RSP57-006`, fleet45 overlap `GEO-002`.
- Reproduction: Start guide visibly shows option+command+P for Workspace files. Oracle desktop workspace.files is primary+P (Cmd+P), with web using primary+alt+P. Integrated key bindings use secondary-shift-f for files and secondary-t for NewTerminal; there is no browser.new primary-T binding. Runtime Cmd-T creates a bash tab.
- Evidence: `screenshots/01-start-guide.png`, `screenshots/08-cmd-t-effect.png`, `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/oracle-numbered-excerpts.txt`.
- Oracle refs: packages/client/ui-sidebar-files/src/client/index.ts:130-139 desktop primary+KeyP; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 desktop primary+KeyT.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16525-16529 visible option+command+P chip; rust/apps/dsh-gpui/src/main.rs:21430-21431 secondary-t NewTerminal and secondary-shift-f ToggleFiles.
### RSP58-007 — Guide vertical overflow still does not implement safe centering

- Classification: **residual**; severity **medium**; fleet57 overlap `RSP57-007`, fleet45 overlap `GEO-003`.
- Reproduction: Inspect exact guide construction. It uses plain justify_center; no safe-center behavior exists. Oracle CSS uses justify-content: safe center so overflowing capsules remain reachable from the top.
- Evidence: `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/oracle-numbered-excerpts.txt`, `static-analysis.json`.
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16318-16328 plain justify_center; rust/apps/dsh-gpui/src/main.rs:16801-16803 trailing 10% spacer exists.
### RSP58-008 — Revealing an existing Files page from the guide still leaves the source guide open and deduplicates across panes

- Classification: **residual**; severity **medium**; fleet57 overlap `RSP57-008`, fleet45 overlap `GEO-004`.
- Reproduction: Exact open_dock_page first searches every primary/secondary/floating pane for kind files. If found it selects/reveals that existing tab and returns before the guide-close path. Oracle open() uses replaceTab and then close() for the source guide.
- Evidence: `excerpts/main-browser-guide-keys-layout.txt`, `excerpts/oracle-numbered-excerpts.txt`, `logs/fleet57-to-725e-relevant-block-compare.json`.
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13950-13987 open_dock_page/open_files_page; block byte-identical to fleet57.
### RSP58-009 — Terminal startup/rendering/input history regressed: five-second blanks are back and echo/history remain wrong

- Classification: **residual, changed/worse from fleet57**; severity **major**; fleet57 overlap `RSP57-009`, fleet45 overlap `TERM-001`.
- Reproduction: Primary probe: press Ctrl-backquote. At 1.5s the terminal viewport is blank; after five more seconds it is still blank with no loading/creating/connecting status or prompt. Type echo RSP58_SHELL_OK and Enter. Output RSP58_SHELL_OK and bash-5.3 appear, but the typed command line and pre-existing prompt history do not. Quick probe: first terminal is blank at 1.5s; after Cmd-T creates a second bash tab it remains blank even five seconds later.
- Evidence: `screenshots/05-terminal-shortcut.png`, `screenshots/06-terminal-after-owner-wait.png`, `screenshots/07-shell-prompt-echo.png`, `screenshots/12-quick-first-terminal.png`, `screenshots/13-quick-cmd-t-after-5s.png`, `runtime-observations.json`.
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:46-55 loading/creating/connecting statuses and retry/readonly presentation; packages/api/terminal-controller/src/terminal.ts:85-121 attach returns baseline/output and exclusive input control.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:14399-14459 terminal fingerprint/pump; rust/apps/dsh-gpui/src/main.rs:15915-16152 integrated terminal render; byte-identical to fleet57.
### RSP58-010 — Multiple Browser pages are structurally possible but still not oracle-accessible as independent pages

- Classification: **residual, narrowed/changed from fleet57**; severity **medium**; fleet57 overlap `RSP57-010`, fleet45 overlap `none direct; first split out as RSP54-010`.
- Reproduction: Exact open_browser_page now creates a fresh UUID on every invocation and popup plumbing can invoke it again, so the old hard dedupe is gone. However the only normal visible entry is the one-shot guide card; after opening Browser the guide closes, More tools is empty, and browser.new/Cmd-T does not exist. A user therefore still has no oracle-equivalent direct way to open a second independent Browser page on demand.
- Evidence: `screenshots/04-browser-open-initial.png`, `screenshots/08-cmd-t-effect.png`, `excerpts/main-browser-guide-keys-layout.txt`, `static-analysis.json`.
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 repeatable browser.new command.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13989-14006 fresh UUID per invocation; rust/apps/dsh-gpui/src/main.rs:14026-14040 popup opens another Browser page; rust/apps/dsh-gpui/src/main.rs:21430 Cmd-T remains NewTerminal.
## Pass/fail matrix

See machine-readable `pass-fail-matrix.json`, `result.json`, `oracle-feature-matrix.json`, `runtime-observations.json`, `static-analysis.json`, and `artifact-manifest.json`.
