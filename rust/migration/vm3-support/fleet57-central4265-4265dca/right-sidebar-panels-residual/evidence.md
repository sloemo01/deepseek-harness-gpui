# fleet57 right-sidebar-panels-residual evidence

- Lane: `right-sidebar-panels-residual`
- Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`
- Immediate fleet56 baseline treated as prior evidence only: `71192adb8480ad4c6102f808a241edc620829e61`
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T14:11:15Z`
- Verdict: **FAIL**, 10 residual defects; no defect fixed wholesale and no new lane-relevant defect identified. RSP57-009 is residual but narrowed because the persistent five-second blank did not reproduce.

## Runtime freshness and serialization

- Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json` candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built at `2026-11-29T13:44:49.602918+00:00`.
- Binary verification at `2026-11-29T14:05:08Z`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).
- Outer lock `/tmp/dsh57-runtime-lock` owner/pid was written and held across primary and quick probes; see `logs/outer-lock.jsonl` and `runtime-outer-summary.json`. Before acquisition, one demonstrably dead/unowned stale lock remnant (pid file only, process absent) was removed and logged in `logs/stale-lock-recovery.jsonl`; no live lane lock was stolen.
- Primary launch `2026-11-29T14:05:09Z`, backend ready `2026-11-29T14:05:25Z`, process exit `0`, lock release `2026-11-29T14:06:06Z`.
- Quick launch `2026-11-29T14:06:07Z`, process exit `0`, lock release `2026-11-29T14:06:43Z`.
- Window metrics: primary `{'height': 820, 'width': 1280, 'x': 160, 'y': 190}`, quick `{'height': 820, 'width': 1280, 'x': 160, 'y': 190}`. Right-sidebar width evidence: `576` CSS px.

## Runtime visual observations

- **cmd_t**: 08a-cmd-t-readonly-right576.png shows a third bash tab after Cmd-T rather than Browser. Its viewport is blank at 1.2 seconds; the quick probe independently shows two bash tabs after Cmd-T. No Browser UI appears.
- **geometry**: At window x=160,width=1280 the captured right-sidebar crop begins at x=864 and is exactly 576 CSS px wide, matching RIGHTBAR_DEFAULT_RATIO 0.45. Guide capsules/columns are centered with the expected spacing and trailing lift, although safe-center overflow remains a static mismatch.
- **more_menu_quick**: 11a-quick-more-menu-right576.png is an unobstructed fresh candidate capture after clicking More tools. It shows only Browse other plugins and Create your plugin; there are no Browser/terminal/custom tool entries and no pin rows. The primary-run crop 02a is byte-identical to this fresh quick crop.
- **shell_echo**: 07a-shell-echo-right576.png shows output RSP57_SHELL_OK and a bash-5.3 prompt after clicking Take control/focusing/typing, but it does not show the typed command line echo RSP57_SHELL_OK or the pre-existing initial prompt history; the screen begins with the command output.
- **shell_menu**: 03a-shell-menu-right576.png shows bash and zsh rows, bash checked, in a small menu anchored to the New terminal card.
- **start_guide**: 10a-quick-start-guide-right576.png and 01b-guide-cards-zoom.png are fresh candidate captures showing exactly three vertically adjacent guide cards: Workspace files, New terminal, and More tools. No Browser card exists. The Workspace files chip visibly shows option+command+P.
- **terminal_quick_blank**: 12a-quick-first-terminal-right576.png shows the first Ctrl-backquote terminal blank at 1.5 seconds with no loading/creating status. However, 13a-quick-cmd-t-blank-right576.png shows two bash tabs, a read-only banner, and a bash-5.3 prompt five seconds after Cmd-T created the second tab. Thus the fleet56 persistent five-second blank symptom did not reproduce in either fresh fleet57 probe, while the transient blank/missing loading state at 1.5 seconds remains.
- **terminal_second_after_five_seconds**: 06a-terminal-blank-right576.png is not blank at 4265dcae: after Ctrl-backquote and a five-second wait it shows two bash tabs, a read-only banner with Take control, and a bash-5.3 prompt/cursor.

## Static exact-candidate comparison

- `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/dsh-gpui/src/shortcuts.rs`, browser support, terminal support, layout, and shortcut ordering files are byte-identical to fleet56 (`logs/relevant-file-content-hashes.json`).
- `rust/crates/client/web/src/browser_app.rs` changed for the separate web shell (time-zone prompt metadata/context/error layout), but its Browser guide row block is byte-identical and the GPUI shell has zero `browser_app` references (`logs/fleet56-to-4265-scope-assessment.json`).
- Mechanical negative checks: no `browser.new` in integrated key bindings or native shortcut registry; no `TerminalBodyView` reference in integrated main; zero More-menu entries; plain `justify_center`; unknown-kind guide fallthrough (`logs/static-mechanical-checks.log`).

## Defects

### RSP57-001 — Browser remains inaccessible from the integrated right-sidebar guide and shortcuts

- Classification: **residual**; severity **critical**; fleet56 overlap `RSP56-001`, fleet55 overlap `RSP55-001`, fleet54 overlap `RSP54-001`, fleet45 overlap `RSP-001` / disposition **residual**.
- Finding: Exact-candidate runtime shows only Workspace files, New terminal, and More tools in the unobstructed guide; Cmd-T creates another bash terminal rather than Browser. Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the unreachable/dead More-menu action branch because menu_entries is empty. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. The separate web-shell Browser row is byte-identical but still does not reach rust/apps/dsh-gpui. The exact integrated GPUI main.rs and lane-relevant support files are byte-identical to fleet56 central 71192ad; post-fleet56 web/time-zone/context/remote/session-title changes do not enter rust/apps/dsh-gpui.
- Reproduction: Launch the exact candidate with an isolated seeded workspace.; Open the right-sidebar Start guide with Cmd-J.; Observe only Workspace files, New terminal, and More tools; no Browser card exists.; Press Cmd-T and observe another bash tab, not Browser.; Inspect exact source: no browser.new command registration exists in the native GPUI shell, while secondary-t is NewTerminal.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16386-16447 fixed Workspace files card; rust/apps/dsh-gpui/src/main.rs:16449-16481 New terminal card; rust/apps/dsh-gpui/src/main.rs:16482-16602 More tools card/menu; no Browser card; rust/apps/dsh-gpui/src/main.rs:16535-16547 empty menu_entries and unreachable browser action; rust/apps/dsh-gpui/src/main.rs:21225 secondary-t is NewTerminal; rust/apps/dsh-gpui/src/shortcuts.rs:239-326 fixed commands plus settings.open only; rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:50 browser.new ordering metadata only
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true; packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser
- Evidence: screenshots/10-quick-start-guide.png, screenshots/10a-quick-start-guide-right576.png, screenshots/11a-quick-more-menu-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, excerpts/main-guide.txt, excerpts/main-keys-layout.txt, excerpts/gpui-shortcut-registry.txt, excerpts/ui-shortcuts-browser-order.txt, static-analysis.json, runtime-observations.json

### RSP57-002 — Rust Browser has no real native web-content carrier or load-completion path

- Classification: **residual**; severity **critical**; fleet56 overlap `RSP56-002`, fleet55 overlap `RSP55-002`, fleet54 overlap `RSP54-002`, fleet45 overlap `RSP-002` / disposition **residual**.
- Finding: Exact-candidate git grep finds no production consumer of pending_requests or handle_loaded/handle_load_failed outside the in-memory browser unit/tests. Browser frame/controller/view support files are byte-identical to fleet56. Even if the dead Browser opening path were reached, MemoryBrowserFrame only queues render requests and the native viewport renders loading text or an empty string.
- Reproduction: Inspect exact candidate source or expose a Browser tab through any future access path.; Load any URL.; MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.; The viewport remains either loading text or an empty string rather than web content.
- Candidate refs: rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69 MemoryBrowserFrame deliberately does not render web content; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:121-123 pending_requests accessor; rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:214-222 queued render requests; rust/crates/client/ui-sidebar-browser/src/units/u169b/controller.rs:46/67 controller owns MemoryBrowserFrame; rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:287-301 viewport renders loading text or empty string
- Oracle refs: packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129 live viewport, restore card, and loading/start placeholders; packages/client/ui-sidebar-browser/src/client/browser/IframeImpl.ts:84-89 every navigation request is shown through the presentation carrier; packages/client/ui-sidebar-browser/src/client/electron/ElectronWebViewImpl.ts:52-86 desktop webview attach/load implementation
- Evidence: excerpts/browser-frame.txt, excerpts/browser-controller.txt, excerpts/browser-view.txt, logs/static-mechanical-checks.log, logs/relevant-file-content-hashes.json, logs/fleet56-to-4265-relevant-block-compare.json

### RSP57-003 — More tools menu has no tool entries or pin customization rows

- Classification: **residual**; severity **major**; fleet56 overlap `RSP56-003`, fleet55 overlap `RSP55-003`, fleet54 overlap `RSP54-003`, fleet45 overlap `none direct; first split out as RSP54-003` / disposition **not applicable**.
- Finding: Exact-candidate source hardcodes let menu_entries: [SidebarMenuEntry<'_>; 0] = [] and passes that empty array to entry_customization::menu_content. Therefore no registered Browser/terminal/custom tool rows and no pin/unpin rows can exist; at most the fixed Browse/Create actions can render. This block is byte-identical to fleet56. The unobstructed quick-probe capture confirms only Browse other plugins and Create your plugin.
- Reproduction: Open the Start guide.; Click More tools.; Compare the menu with the oracle GuideMoreMenu entries list: no registered tool entries or pin controls are present.; Inspect exact source: menu_entries is a zero-length array.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16482-16602 More tools card/menu; rust/apps/dsh-gpui/src/main.rs:16535 menu_entries zero-length array; rust/apps/dsh-gpui/src/main.rs:16570-16578 empty array passed to menu_content
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and then closes the guide; packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-170 visible entries and More menu entry/pin list; packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 guide uses 14px gap, safe center, 14px/24px padding, and 10% collapsible trailing spacer
- Evidence: screenshots/11-quick-more-tools-menu.png, screenshots/11a-quick-more-menu-right576.png, excerpts/main-guide.txt, excerpts/oracle-numbered-excerpts.txt, logs/static-mechanical-checks.log, static-analysis.json, runtime-observations.json

### RSP57-004 — Missing terminal recovery state is implemented but not integrated

- Classification: **residual**; severity **major**; fleet56 overlap `RSP56-004`, fleet55 overlap `RSP55-004`, fleet54 overlap `RSP54-004`, fleet45 overlap `RSP-003` / disposition **residual**.
- Finding: TerminalBodyView implements a missing-terminal centered recovery surface, but exact-candidate integrated GPUI main.rs never references TerminalBodyView. The integrated terminal path instead appends bottom error text for failed terminal state and can fall through to the guide. Support files and the integrated terminal render block are byte-identical to fleet56.
- Reproduction: Arrange for a terminal tab to reference a missing terminal or fail creation with missingTerminal.; Open that tab in the integrated right sidebar.; The integrated path does not construct TerminalBodyView, so the centered artwork/alert/New terminal recovery surface is absent.
- Candidate refs: rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:239-327 TerminalBodyView implementation; rust/apps/dsh-gpui/src/main.rs:15998-16011 integrated bottom error text path; rust/apps/dsh-gpui/src/main.rs:16171-16606 missing/unknown kinds fall into guide else
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/New terminal action; packages/client/ui-sidebar-terminal/src/client/terminal.tsx:47-56 loading/creating/connecting status and read-only control
- Evidence: excerpts/terminal-view.txt, excerpts/main-terminal-render.txt, excerpts/main-guide.txt, logs/static-mechanical-checks.log, static-analysis.json

### RSP57-005 — Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable

- Classification: **residual**; severity **major**; fleet56 overlap `RSP56-005`, fleet55 overlap `RSP55-005`, fleet54 overlap `RSP54-005`, fleet45 overlap `RSP-004` / disposition **residual**.
- Finding: The exact integrated render chain handles terminal/files/text/browser and then uses the Start guide as the final else for every other kind. tab.unavailable exists only inside narrow text/browser missing-key branches. Thus an unknown kind is misidentified as a guide rather than receiving the oracle TabSlot fallback. The block is byte-identical to fleet56.
- Reproduction: Create or restore a right-sidebar tab whose kind is not terminal/files/text/browser.; Activate it.; The final else renders the Start guide rather than tab.unavailable.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16159-16170 narrow browser missing-key fallback; rust/apps/dsh-gpui/src/main.rs:16171-16606 final else renders guide
- Oracle refs: packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:238-251 TabSlot fallback renders tab.unavailable; packages/client/ui-sidebar-right/src/client/locales.ts:93 tab.unavailable copy
- Evidence: excerpts/main-guide.txt, excerpts/oracle-numbered-excerpts.txt, static-analysis.json, logs/fleet56-to-4265-relevant-block-compare.json

### RSP57-006 — Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip

- Classification: **residual**; severity **major**; fleet56 overlap `RSP56-006`, fleet55 overlap `RSP55-006`, fleet54 overlap `RSP54-006`, fleet45 overlap `GEO-002` / disposition **residual**.
- Finding: The oracle registers Browser desktop primary+KeyT and Files desktop primary+KeyP. Exact candidate binds secondary-t to NewTerminal, binds secondary-shift-f to ToggleFiles, and has no browser.new registration. Runtime Cmd-T creates another bash tab. Simultaneously the visible Files guide chip is hardcoded to option+command+P, matching neither the oracle nor the actual binding.
- Reproduction: Open the Start guide and inspect the Workspace files chip: it shows option+command+P.; Press Cmd-T in the integrated app.; Observe another bash terminal, not Browser.; Inspect exact key bindings: secondary-t is NewTerminal, secondary-shift-f is ToggleFiles, and browser.new is absent.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16381-16385 hardcoded files shortcut chip; rust/apps/dsh-gpui/src/main.rs:21225 secondary-t NewTerminal; rust/apps/dsh-gpui/src/main.rs:21226/21283 secondary-shift-f ToggleFiles; rust/apps/dsh-gpui/src/shortcuts.rs:239-326 no browser.new registration
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true; packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25 Browser guide entry command browser.new; packages/client/ui-sidebar-browser/src/client/index.ts:47-63 browser.new desktop primary+KeyT opens sidebar kind browser; packages/client/ui-sidebar-files/src/client/index.ts:130-139 workspace.files desktop primary+KeyP
- Evidence: screenshots/10a-quick-start-guide-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, excerpts/main-guide.txt, excerpts/main-keys-layout.txt, excerpts/gpui-shortcut-registry.txt, excerpts/oracle-numbered-excerpts.txt, runtime-observations.json

### RSP57-007 — Guide vertical overflow does not implement safe centering

- Classification: **residual**; severity **medium**; fleet56 overlap `RSP56-007`, fleet55 overlap `RSP55-007`, fleet54 overlap `RSP54-007`, fleet45 overlap `GEO-003` / disposition **residual**.
- Finding: The oracle uses justify-content: safe center so an overflowing guide starts at its top and all capsules remain reachable. Exact candidate uses GPUI plain .justify_center() in the guide and contains no safe-center implementation. The guide block is byte-identical to fleet56.
- Reproduction: Force the right-sidebar guide content taller than the available pane, for example with additional entries or a short height.; Scroll to the top.; Plain centering can keep leading content unreachable; the oracle requires safe centering.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:16174-16184 plain justify_center and overflow_y_scroll
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28 safe centering, spacing, padding, trailing spacer
- Evidence: excerpts/main-guide.txt, excerpts/oracle-numbered-excerpts.txt, logs/static-mechanical-checks.log

### RSP57-008 — Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes

- Classification: **residual**; severity **medium**; fleet56 overlap `RSP56-008`, fleet55 overlap `RSP55-008`, fleet54 overlap `RSP54-008`, fleet45 overlap `GEO-004` / disposition **residual**.
- Finding: The oracle always opens/replaces the guide and then closes the guide. Exact open_dock_page first searches primary, secondary, and floating panes for an existing tab with the same kind and returns after selecting it, before the active-guide close logic. Therefore invoking Files from a guide while Files already exists elsewhere leaves the guide open and prevents an independent page. The block is byte-identical to fleet56.
- Reproduction: Open a Files page in one right-dock pane.; Open a Start guide in another tab/pane.; Invoke Workspace files from the guide.; open_dock_page finds the existing files kind, selects it, expands the dock, and returns before closing the source guide.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13896-13928 open_dock_page dedupe/early return before guide close; rust/apps/dsh-gpui/src/main.rs:13930-13933 open_files_page
- Oracle refs: packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142 opening a guide entry replaces the guide and then closes the guide
- Evidence: excerpts/main-browser-actions.txt, excerpts/oracle-numbered-excerpts.txt, logs/fleet56-to-4265-relevant-block-compare.json

### RSP57-009 — Terminal startup/attachment states remain wrong: transient blank missing status and input/history loss persist

- Classification: **residual (changed/narrowed from fleet56)**; severity **major**; fleet56 overlap `RSP56-009`, fleet55 overlap `RSP55-009`, fleet54 overlap `RSP54-009`, fleet45 overlap `TERM-001` / disposition **residual**.
- Finding: Exact-candidate runtime is improved but still defective. The fleet56 persistent five-second blank terminal symptom did not reproduce: both the shell-chooser-first primary path (06a) and shortcut-only quick path (13a) show a read-only banner and bash-5.3 prompt after five seconds. Nevertheless, 12a shows the first shortcut-created terminal entirely blank at 1.5 seconds with no oracle loading/creating/connecting status, and after Take control plus typing echo RSP57_SHELL_OK, 07a shows only the output and a fresh bash prompt; it omits both the typed command line and the pre-existing initial prompt history despite the oracle attach contract yielding a serialized screen baseline. Cmd-T still creates bash rather than Browser. Integrated terminal/render and controller files are byte-identical to fleet56, so the changed blank timing is a runtime behavioral improvement rather than a right-sidebar source fix.
- Reproduction: Path A: open a terminal through the shell chooser, press Ctrl-backquote, and wait five seconds.; Click Take control, focus the terminal, type echo RSP57_SHELL_OK, and press Enter; compare visible input/history with the oracle screen baseline contract.; Path B: from the guide press Ctrl-backquote once, then Cmd-T, and wait five seconds; compare the shortcut-created terminal surface.; In both paths Cmd-T creates bash rather than Browser.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:15775-16011 integrated terminal render and bottom error path; rust/crates/api/terminal-controller/src/units/u004c/model.rs:337-470 reattach/consume lifecycle; rust/crates/api/terminal-controller/src/units/u004c/client.rs:118-161 view/refresh client behavior
- Oracle refs: packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45 missingTerminal centered artwork/copy/New terminal action; packages/client/ui-sidebar-terminal/src/client/terminal.tsx:47-56 loading/creating/connecting status and read-only control; packages/client/ui-sidebar-terminal/src/client/terminal.tsx:157-166 snapshot reset/write/acknowledgement; packages/api/terminal-controller/src/client/model.ts:124-152 refresh uses inventory/preferred shell and reports missingTerminal; packages/api/terminal-controller/src/terminal.ts:85-121 attach returns a serialized screen baseline before output
- Evidence: screenshots/05-terminal-shortcut.png, screenshots/06a-terminal-blank-right576.png, screenshots/07a-shell-echo-right576.png, screenshots/08a-cmd-t-readonly-right576.png, screenshots/12a-quick-first-terminal-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, runtime-observations.json, logs/runtime-actions.jsonl, logs/runtime-actions-quick.jsonl, excerpts/terminal-client.txt, excerpts/terminal-model.txt, excerpts/main-terminal-render.txt

### RSP57-010 — Browser cannot support multiple simultaneous pages despite oracle multiple=true

- Classification: **residual**; severity **medium**; fleet56 overlap `RSP56-010`, fleet55 overlap `RSP55-010`, fleet54 overlap `RSP54-010`, fleet45 overlap `none direct; first split out as RSP54-010` / disposition **not applicable**.
- Finding: This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract. open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.
- Reproduction: Create one Browser page.; Invoke Browser creation again.; open_browser_page delegates to open_dock_page, which deduplicates the browser kind across all panes instead of constructing an independent Browser page.
- Candidate refs: rust/apps/dsh-gpui/src/main.rs:13896-13928 cross-pane kind dedupe; rust/apps/dsh-gpui/src/main.rs:13935-13937 open_browser_page delegation; rust/apps/dsh-gpui/src/main.rs:13939-13953 single BrowserController construction path
- Oracle refs: packages/client/ui-sidebar-browser/src/client/definition.tsx:19 multiple=true
- Evidence: excerpts/main-browser-actions.txt, excerpts/oracle-numbered-excerpts.txt

## Pass/fail matrix

| Row | Result | Check |
|---|---|---|
| BIN-001 | pass | exact manifest binary freshness |
| LOCK-001 | pass | runtime serialization and cleanup |
| GEO-001 | pass | default right-sidebar geometry at 1280px |
| GUIDE-GEOM-001 | pass | guide capsule geometry and trailing spacer |
| SHELL-CHOOSER-001 | pass | shell chooser rows and selection affordance |
| TERM-PAINT-001 | pass | terminal can paint a prompt within five seconds on measured primary and quick paths |
| RSP57-001 | fail | Browser remains inaccessible from the integrated right-sidebar guide and shortcuts |
| RSP57-002 | fail | Rust Browser has no real native web-content carrier or load-completion path |
| RSP57-003 | fail | More tools menu has no tool entries or pin customization rows |
| RSP57-004 | fail | Missing terminal recovery state is implemented but not integrated |
| RSP57-005 | fail | Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable |
| RSP57-006 | fail | Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip |
| RSP57-007 | fail | Guide vertical overflow does not implement safe centering |
| RSP57-008 | fail | Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes |
| RSP57-009 | fail | Terminal startup/attachment states remain wrong: transient blank missing status and input/history loss persist |
| RSP57-010 | fail | Browser cannot support multiple simultaneous pages despite oracle multiple=true |

## Artifact discipline

No product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only.
