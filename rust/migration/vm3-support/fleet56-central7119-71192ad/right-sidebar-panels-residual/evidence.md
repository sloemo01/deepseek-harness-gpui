# right-sidebar-panels-residual fleet56 validation evidence

- Lane: `right-sidebar-panels-residual`
- Candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- Fleet55 baseline treated as prior evidence only: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Fleet45 overlap reference: `94dca89161d346718661593dcac0d0b06be36273` (`logs/fleet45-defect-baseline-reference.json`)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Generated: `2026-11-29T13:25:31Z`
- Verdict: **FAIL**, 10 residual defects; no new defect count added beyond the refined terminal classification.

## Runtime provenance

- Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json` candidate `71192adb8480ad4c6102f808a241edc620829e61`, built at `2026-11-29T13:05:31.842708+00:00`.
- Binary verification at `2026-11-29T13:06:59Z`: sha256/size exact for `dsh` and `dsh-gpui` (`logs/binary-verification.json`).
- Primary launch `2026-11-29T13:10:10Z`, backend ready `13:10:27Z`, first guide screenshot `13:11:01Z`, terminal screenshots through `13:11:19Z`, process exit 0 and lock release `13:11:24Z` (`runtime-summary.json`).
- Quick serialized relaunch `2026-11-29T13:18:52Z`, backend ready `13:19:07Z`, unobstructed guide screenshot `13:19:15Z`, More menu screenshot `13:19:16Z`, first terminal screenshot `13:19:18Z`, five-second Cmd-T screenshot `13:19:24Z`, process exit 0 and lock release `13:19:28Z` (`runtime-quick-summary.json`, `logs/runtime-actions-quick.jsonl`).
- Lock `/tmp/dsh56-runtime-lock` was acquired with owner/pid, never stolen; isolated `/tmp/dsh56-right-sidebar-panels-runtime` was removed.
- Window metrics after open: x=160, y=190, width=1280, height=820; right-sidebar crop x=864..1440 = exactly 576 CSS px.

## Runtime caveat and visual observations

The inherited first driver clicked the collapsed rail settings control while looking for a session control. As a result `01-start-guide.png` and `01a/01b` contain an in-app Settings sheet and are **not** used as product proof. The sheet was closed by the next click; `02-more-tools-menu.png` is unobstructed and is the valid guide capture. `02b-guide-cards-zoom.png` is derived from that unobstructed frame.

- `02b-guide-cards-zoom.png`: exactly three cards — Workspace files, New terminal, More tools. No Browser card. Files chip visibly shows `⌥ ⌘ P`.
- `03a-shell-menu-right576.png`: bash and zsh rows; bash checked.
- `06a-terminal-blank-right576.png`: despite its inherited filename, it is **not blank** at fleet56. It shows two bash tabs, a read-only banner with Take control, and a bash-5.3 prompt after five seconds.
- `07a-shell-echo-right576.png`: output `RSP56_SHELL_OK` and a bash prompt, but no typed `echo RSP56_SHELL_OK` command line or prior prompt history.
- `08a-cmd-t-readonly-right576.png`: Cmd-T creates a third bash tab, not Browser; the primary-run viewport is blank at a 1.2-second capture. The separate quick probe supplies the decisive five-second evidence: `13a-quick-cmd-t-blank-right576.png` is entirely blank five seconds after Cmd-T created the second tab, and `12a` shows the first shortcut-created terminal blank at 1.5 seconds.
- Quick unobstructed More/Cmd-T probe: quick probe finished; guide_opened=True backend_ready=True.

## Static exact-commit comparison

Static inspection used `git show 71192adb...:path` only, never mutable parent-checkout source. Exact mechanical comparison shows these blocks byte-identical to fleet55 central `973e205`:

- open_dock through open_browser
- browser fallback through complete guide
- integrated terminal render before files
- shell key bindings function
- application bind-keys array
- separate web-shell Browser guide row

Browser frame/controller/view, terminal view/controller/model, ui-core layout, and ui-shortcuts ordering files are also byte-identical. Among integrated GPUI/right-sidebar files, only `rust/apps/dsh-gpui/src/main.rs` has a diff, and that diff is unrelated question-reply copy feedback/settings tests plus test harness setup. The separate standalone-web `browser_app.rs` changed substantially outside GPUI; the exact Browser guide-row block nevertheless remains byte-identical and GPUI still has zero `browser_app` references (`logs/fleet55-to-7119-relevant-diff.txt`).

Important exact candidate references are in `static-analysis.json`; line-numbered source extracts are under `excerpts/`, especially `main-accurate-line-ranges.txt`, `main-guide.txt`, `main-keys-layout.txt`, `main-browser-actions.txt`, and `main-terminal-render.txt`. Oracle line-numbered extracts are in `excerpts/oracle-numbered-excerpts.txt`.

## Defect dispositions

### RSP56-001 — Browser remains inaccessible from the integrated right-sidebar guide and shortcuts

- Classification: **residual**; severity **critical**; fleet55 overlap `RSP55-001`, fleet54 overlap `RSP54-001`, fleet45 overlap `RSP-001` / disposition **residual**.
- Finding: Exact-candidate runtime shows only Workspace files, New terminal, and More tools in the unobstructed guide; Cmd-T creates another bash terminal rather than Browser. Exact-candidate GPUI main.rs has no browser.new or NewBrowser binding and no Browser guide row. The only open_browser_page caller is the unreachable/dead More-menu action branch because the menu entry array is empty. browser.new appears in ui-shortcuts only as ordering metadata; the native shortcut registry registers fixed commands and settings.open only. The separate web-shell Browser row still does not reach rust/apps/dsh-gpui.
- Reproduction: Launch the exact candidate with an isolated seeded workspace.; Open the right-sidebar Start guide with Cmd-J.; Observe only Workspace files, New terminal, and More tools; no Browser card exists.; Press Cmd-T and observe a third bash tab, not Browser.; Inspect exact source: no browser.new command registration exists in the native GPUI shell, while secondary-t is NewTerminal.
- Evidence: screenshots/02-more-tools-menu.png, screenshots/02b-guide-cards-zoom.png, screenshots/08a-cmd-t-readonly-right576.png, excerpts/main-guide.txt, excerpts/main-keys-layout.txt, excerpts/gpui-shortcut-registry.txt, excerpts/ui-shortcuts-browser-order.txt, static-analysis.json, runtime-observations.json

### RSP56-002 — Rust Browser has no real native web-content carrier or load-completion path

- Classification: **residual**; severity **critical**; fleet55 overlap `RSP55-002`, fleet54 overlap `RSP54-002`, fleet45 overlap `RSP-002` / disposition **residual**.
- Finding: Exact-candidate git grep finds no production consumer of pending_requests or handle_loaded/handle_load_failed outside this in-memory browser unit/tests. Browser frame/controller/view support files are byte-identical to fleet55. Even if the dead Browser opening path were reached, MemoryBrowserFrame only queues render requests and the native viewport renders loading text or an empty string.
- Reproduction: Inspect exact candidate source or expose a Browser tab through any future access path.; Load any URL.; MemoryBrowserFrame only stores pending_requests; no production carrier consumes them or reports load completion.; The viewport remains either loading text or an empty string rather than web content.
- Evidence: excerpts/browser-frame.txt, excerpts/browser-controller.txt, excerpts/browser-view.txt, logs/static-mechanical-checks.log, logs/fleet55-to-7119-relevant-block-compare.json

### RSP56-003 — More tools menu has no tool entries or pin customization rows

- Classification: **residual**; severity **major**; fleet55 overlap `RSP55-003`, fleet54 overlap `RSP54-003`, fleet45 overlap `none direct; first split out as RSP54-003` / disposition **not applicable**.
- Finding: Exact-candidate source hardcodes let menu_entries: [SidebarMenuEntry<'_>; 0] = [] and passes that empty array to entry_customization::menu_content. Therefore no registered Browser/terminal/custom tool rows and no pin/unpin rows can exist; at most the fixed Browse/Create actions can render. This block is byte-identical to fleet55. Unobstructed quick-probe screenshot 11 confirms only Browse other plugins and Create your plugin.
- Reproduction: Open the Start guide.; Click More tools.; Compare the menu with the oracle GuideMoreMenu entries list: no registered tool entries or pin controls are present.; Inspect exact source: menu_entries is a zero-length array.
- Evidence: screenshots/11-quick-more-tools-menu.png, screenshots/11a-quick-more-menu-right576.png, excerpts/main-guide.txt, excerpts/oracle-numbered-excerpts.txt, logs/static-mechanical-checks.log, static-analysis.json

### RSP56-004 — Missing terminal recovery state is implemented but not integrated

- Classification: **residual**; severity **major**; fleet55 overlap `RSP55-004`, fleet54 overlap `RSP54-004`, fleet45 overlap `RSP-003` / disposition **residual**.
- Finding: TerminalBodyView implements the oracle missingTerminal artwork/copy/action, but exact-candidate integrated GPUI main.rs never references TerminalBodyView. The integrated terminal path instead appends bottom error text for failed terminal state and can fall through to the guide. Support files and the integrated terminal render block are byte-identical to fleet55.
- Reproduction: Arrange for a terminal tab to reference a missing terminal or fail creation with missingTerminal.; Open that tab in the integrated right sidebar.; The integrated path does not construct TerminalBodyView, so the centered artwork/alert/New terminal recovery surface is absent.
- Evidence: excerpts/terminal-view.txt, excerpts/main-terminal-render.txt, excerpts/main-guide.txt, logs/static-mechanical-checks.log, static-analysis.json

### RSP56-005 — Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable

- Classification: **residual**; severity **major**; fleet55 overlap `RSP55-005`, fleet54 overlap `RSP54-005`, fleet45 overlap `RSP-004` / disposition **residual**.
- Finding: The exact integrated render chain handles terminal/files/text/browser and then uses the Start guide as the final else for every other kind. tab.unavailable exists only inside narrow text/browser missing-key branches. Thus an unknown kind is misidentified as a guide rather than receiving the unavailable-state treatment. The block is byte-identical to fleet55.
- Reproduction: Create or restore a right-sidebar tab whose kind is not terminal/files/text/browser.; Activate it.; The final else renders the Start guide rather than tab.unavailable.
- Evidence: excerpts/main-guide.txt, static-analysis.json, logs/fleet55-to-7119-relevant-block-compare.json

### RSP56-006 — Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip

- Classification: **residual**; severity **major**; fleet55 overlap `RSP55-006`, fleet54 overlap `RSP54-006`, fleet45 overlap `GEO-002` / disposition **residual**.
- Finding: The oracle registers Browser desktop primary+KeyT and Files desktop primary+KeyP. Exact candidate binds secondary-t to NewTerminal, binds secondary-shift-f to ToggleFiles, and has no browser.new registration. Runtime Cmd-T creates another bash tab. Simultaneously the visible Files guide chip is hardcoded to option+command+P, matching neither the oracle nor the actual binding.
- Reproduction: Open the Start guide and inspect the Workspace files chip: it shows option+command+P.; Press Cmd-T in the integrated app.; Observe another bash terminal, not Browser.; Inspect exact key bindings: secondary-t is NewTerminal, secondary-shift-f is ToggleFiles, and browser.new is absent.
- Evidence: screenshots/02b-guide-cards-zoom.png, screenshots/08a-cmd-t-readonly-right576.png, excerpts/main-guide.txt, excerpts/main-keys-layout.txt, excerpts/gpui-shortcut-registry.txt, excerpts/oracle-numbered-excerpts.txt, runtime-observations.json

### RSP56-007 — Guide vertical overflow does not implement safe centering

- Classification: **residual**; severity **medium**; fleet55 overlap `RSP55-007`, fleet54 overlap `RSP54-007`, fleet45 overlap `GEO-003` / disposition **residual**.
- Finding: The oracle uses justify-content: safe center so an overflowing guide starts at its top and all capsules remain reachable. Exact candidate uses GPUI plain .justify_center() in the guide and contains no safe-center implementation. The guide block is byte-identical to fleet55.
- Reproduction: Force the right-sidebar guide content taller than the available pane, for example with additional entries or a short height.; Scroll to the top.; Plain centering can keep leading content unreachable; the oracle requires safe centering.
- Evidence: excerpts/main-guide.txt, excerpts/oracle-numbered-excerpts.txt, logs/static-mechanical-checks.log

### RSP56-008 — Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes

- Classification: **residual**; severity **medium**; fleet55 overlap `RSP55-008`, fleet54 overlap `RSP54-008`, fleet45 overlap `GEO-004` / disposition **residual**.
- Finding: The oracle always opens/replaces the guide and then closes the guide. Exact open_dock_page first searches primary, secondary, and floating panes for an existing tab with the same kind and returns after selecting it, before the active-guide close logic. Therefore invoking Files from a guide while Files already existing elsewhere leaves the guide open and prevents an independent page. The block is byte-identical to fleet55.
- Reproduction: Open a Files page in one right-dock pane.; Open a Start guide in another tab/pane.; Invoke Workspace files from the guide.; open_dock_page finds the existing files kind, selects it, expands the dock, and returns before closing the source guide.
- Evidence: excerpts/main-browser-actions.txt, excerpts/oracle-numbered-excerpts.txt, logs/fleet55-to-7119-relevant-block-compare.json

### RSP56-009 — Fresh terminal startup remains blank on the shortcut path and attachment lifecycle still loses shell input/history

- Classification: **residual (path/timing-dependent: shortcut-path blankness reproduced; input/history loss persists)**; severity **major**; fleet55 overlap `RSP55-009`, fleet54 overlap `RSP54-009`, fleet45 overlap `TERM-001` / disposition **residual**.
- Finding: Exact-candidate runtime is path/timing-dependent but still defective. In the shell-chooser-first primary run, 06a shows a read-only banner and bash prompt in the second tab after five seconds. In the unobstructed shortcut-only quick probe, 12a shows the first Ctrl-backquote terminal blank at 1.5 seconds and 13a shows two bash tabs with an entirely blank terminal surface five seconds after Cmd-T created the second tab; that crop is byte-identical to the fleet55 blank crop but is a fresh fleet56 capture. After Take control and typing echo RSP56_SHELL_OK in the primary run, 07a shows only the output and a fresh bash prompt; it omits both the typed command line and the pre-existing initial prompt history, despite the oracle attach contract yielding a serialized screen baseline. Cmd-T still creates bash rather than Browser. Integrated terminal/render and controller files are byte-identical to fleet55.
- Reproduction: Path A: open a terminal through the shell chooser, press Ctrl-backquote, and wait five seconds; this path painted a prompt/read-only banner in the primary run.; Click Take control, focus the terminal, type echo RSP56_SHELL_OK, and press Enter; observe output without the typed command line or prior prompt history.; Path B: from the guide press Ctrl-backquote once, then Cmd-T, and wait five seconds; the quick probe shows two bash tabs and an entirely blank surface.; In both paths Cmd-T creates bash rather than Browser.
- Evidence: screenshots/05-terminal-shortcut.png, screenshots/06a-terminal-blank-right576.png, screenshots/07a-shell-echo-right576.png, screenshots/08a-cmd-t-readonly-right576.png, screenshots/12a-quick-first-terminal-right576.png, screenshots/13a-quick-cmd-t-blank-right576.png, runtime-observations.json, logs/runtime-actions.jsonl, excerpts/terminal-client.txt, excerpts/terminal-model.txt, excerpts/main-terminal-render.txt

### RSP56-010 — Browser cannot support multiple simultaneous pages despite oracle multiple=true

- Classification: **residual**; severity **medium**; fleet55 overlap `RSP55-010`, fleet54 overlap `RSP54-010`, fleet45 overlap `none direct; first split out as RSP54-010` / disposition **not applicable**.
- Finding: This remains latent/inaccessible at runtime because Browser access is missing, but it is a direct static mismatch with the oracle contract. open_browser_page delegates to open_dock_page, which searches every primary/secondary/floating pane for tab.id == browser and returns that existing tab instead of constructing another BrowserController.
- Reproduction: Create one Browser page.; Invoke Browser creation again.; open_browser_page delegates to open_dock_page, which deduplicates the browser kind across all panes instead of constructing an independent Browser page.
- Evidence: excerpts/main-browser-actions.txt, excerpts/oracle-numbered-excerpts.txt

## Pass/fail matrix

| Row | Result | Check |
|---|---|---|
| BIN-001 | pass | exact manifest binary freshness |
| LOCK-001 | pass | runtime serialization and cleanup |
| GEO-001 | pass | default right-sidebar geometry at 1280px |
| GUIDE-GEOM-001 | pass | guide capsule geometry and trailing spacer |
| SHELL-CHOOSER-001 | pass | shell chooser rows and selection affordance |
| TERM-PAINT-001 | pass | shell-chooser-first second terminal can paint within five seconds |
| RSP56-001 | fail | Browser remains inaccessible from the integrated right-sidebar guide and shortcuts |
| RSP56-002 | fail | Rust Browser has no real native web-content carrier or load-completion path |
| RSP56-003 | fail | More tools menu has no tool entries or pin customization rows |
| RSP56-004 | fail | Missing terminal recovery state is implemented but not integrated |
| RSP56-005 | fail | Unknown sidebar tab kinds fall through to the Start guide instead of tab.unavailable |
| RSP56-006 | fail | Workspace-files/Browser shortcut semantics diverge from the oracle and visible shortcut chip |
| RSP56-007 | fail | Guide vertical overflow does not implement safe centering |
| RSP56-008 | fail | Revealing an existing Files page from the guide leaves the source guide open and deduplicates across panes |
| RSP56-009 | fail | Fresh terminal startup remains blank on the shortcut path and attachment lifecycle still loses shell input/history |
| RSP56-010 | fail | Browser cannot support multiple simultaneous pages despite oracle multiple=true |

## Artifact discipline

No product source was edited; no commits/pushes/PRs were made. No binaries, node_modules, target directories, payload caches, or runtime state were copied. Artifacts are screenshots, logs, JSON, small scripts, and source excerpts only.
