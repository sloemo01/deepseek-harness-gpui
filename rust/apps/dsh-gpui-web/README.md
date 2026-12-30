# dsh-gpui-web

English | [中文](README.zh.md)

Browser build of the DSH GPUI client. On `wasm32-unknown-unknown` the library boots gpui's web backend (`rust/vendor/gpui_platform/src/web`) into a `<canvas id="dsh-gpui">`; natively it is empty. The design, dependency-pruning map, and milestones live in [`rust/vendor/GPUI-WASM-PLAN.md`](../../vendor/GPUI-WASM-PLAN.md).

The Leptos client (`apps/web`, `crates/client/web`) remains the shipped browser client until this crate reaches parity.

## Contents

- [Build](#build) and [run against dsh-web](#run-against-dsh-web)
- [Smoke test](#smoke-test) and [measurements](#measurements)
- [Client features](#client-features): composer menus, sidebar, workspaces, settings, files, terminal, browser
- [Global panels](#global-panels): Trash, selection mode, plugins, automation, trajectory, account
- [PTC smoke test](#ptc-smoke-test)
- [Parity with the original client](#parity-with-the-original-client)
- [Secrets](#secrets)
- [Troubleshooting](#troubleshooting)

## Build

Requires the `wasm32-unknown-unknown` target and a `wasm-bindgen` CLI matching the `wasm-bindgen` version in `rust/Cargo.lock` (or `WASM_BINDGEN` pointing at one).

```bash
cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev
```

The builder compiles into `rust/target/wasm` and writes `index.html`, `gpui.css`, the wasm-bindgen glue, and the wasm module to `<dist>/gpui/`, where `<dist>` defaults to `DSH_WEB_DIST` or `apps/web/dist`. The payload contains no handwritten JavaScript; the glue starts the module itself.

The hero uses the shared GPUI theme, locale, workspace chip, agent-preset seat, and composer. The browser registers the bundled Inter Latin 400/500/600 and JetBrains Mono Latin 400 faces (Fontsource 5.2.8, OFL) alongside the shared Montserrat faces. The four compressed assets use 93,556 bytes.

## Run against dsh-web

Build both dist entry points and start the backend from the Rust workspace.

```bash
CARGO_TARGET_DIR="$PWD/target/wasm" cargo run -p dsh-app-web --bin dsh-web-build -- --profile dev
cargo run -p dsh-gpui-web --bin dsh-gpui-web-build -- --profile dev
cargo build -p dsh-app-web --bin dsh-web
target/debug/dsh-web --port 3080
```

Open the token-bearing URL printed by `dsh-web` to establish the login cookie, then go to `http://127.0.0.1:3080/gpui/` on the same origin. The hero reads presets with `agentPresets/list` and follows `workspace/follow` and `$events` over the remote mux.

## Smoke test

Put the launcher URL in a private file and pass it with `--entry-url-file`.

```bash
node apps/dsh-gpui-web/smoke/smoke.mjs --url http://127.0.0.1:3080/gpui/ \
  --entry-url-file /tmp/dsh-entry-url --frames 300 --screenshot /tmp/gpui.png
```

The smoke test waits for the Host event stream, workspace baseline, preset roster, and first paint. It then runs warm-up repaints, waits until wasm linear memory is unchanged for three samples 500 ms apart, drives the requested number of repaints, and reports linear memory and GPU counters at boot, after first paint, once settled, and after steady state. Growth between first paint and the settled sample is reported as `warmupGrowthBytes`; the gate fails on page errors, missed frames, or any linear-memory growth after the settled sample by default. Use `--chromium` to specify a Chromium executable when Playwright's bundled browser is unavailable.

## Measurements

Milestone 1 boot surface (animated quads requesting a frame on every render), headless Chromium 1280×800 at device pixel ratio 1:

| Measure | Release (bytes) | Dev (bytes) |
| --- | --- | --- |
| Linear memory at boot | 6,946,816 | 7,405,568 |
| Linear memory after first paint | 6,946,816 | 7,405,568 |
| Linear memory after ~300 further animated frames | 6,946,816 | 7,405,568 |
| Steady-state growth | 0 | 0 |
| GPU instance buffers | 8,192 | 8,192 |
| Instance bytes uploaded per frame | 1,264 | 1,264 |
| wasm module (no wasm-opt) | 4,135,874 | 47,867,598 |

Milestone 2 home hero, dev profile, 1280×800 at device pixel ratio 1. The browser used headless Chromium 156 with SwiftShader, an authenticated `dsh-web` connection, and a workspace created through the Host API. The Linux native comparison used `dsh-gpui` on Xvfb with lavapipe, displaying the blank-session hero in the desktop shell without a connected desktop Host.

| Measure | Bytes |
| --- | ---: |
| Browser linear memory at boot | 16,908,288 |
| Browser linear memory after the hero loads | 16,908,288 |
| Browser linear memory after 300 more repaints | 16,908,288 |
| Browser steady-state growth | 0 |
| GPU instance buffers | 16,384 |
| GPU atlas textures | 1,048,576 |
| GPU intermediate path targets | 0 |
| Browser linear memory plus tracked renderer GPU allocations | 17,973,248 |
| Linux native process RSS | 190,824,448 |
| GPUI wasm module (no wasm-opt) | 59,214,958 |

GPU counters cover allocations tracked by the GPUI renderer. The browser figure excludes the Chromium process and compositor footprint. Native RSS is the `VmRSS` sample converted from KiB to bytes.

### Text and atlas verification

Add `--text true` to the authenticated smoke command to render the text fixture, churn the glyph atlas, compare the restored text pixels, and repaint a 32-line surface for 300 frames. The Linux reference uses the same text and font files.

```bash
cargo build -p dsh-gpui-web --features native-text-fixture --example dsh-gpui-web-text-native
target/debug/examples/dsh-gpui-web-text-native
```

At 1280×800 and device pixel ratio 1 the reference exercised Latin kerning, ligatures, an explicitly decomposed acute accent, and fractional positions at three font weights. The five ink rectangles measured at 50% luminance matched within one pixel per edge. All five bottom edges matched. The two rasterizers produce slightly different antialiasing coverage.

| Measure | Bytes |
| --- | ---: |
| Browser linear memory before atlas pressure | 16,908,288 |
| Browser linear memory after atlas pressure | 19,070,976 |
| Browser linear memory after 300 text-heavy repaints | 19,070,976 |
| Text-heavy steady-state growth | 0 |
| Monochrome GPU atlas after pressure | 4,194,304 |
| GPU instance buffers during text-heavy repaints | 266,240 |
| Renderer instance and path scratch capacity | 5,896 |

The test evicted 5,138 tiles. After repacking, five pixels in the reference crop changed by one level in one 8-bit channel. The steady-state GPU and renderer scratch allocations stayed constant.


### Composer turn

The GPUI shell creates a session with `session/create`, waits for the initial `session/follow` snapshot, then submits using `session/prompt`. It renders user and assistant text from the bounded session projection and shows assistant deltas as they arrive.

With the dist built, run the keyless browser test from `rust/`:

```bash
cargo build -p dsh-app-web --bin dsh-web
cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock
node apps/dsh-gpui-web/smoke/composer-e2e.mjs --screenshot /tmp/gpui-turn.png
```

The test starts `dsh-web` with an isolated profile and the repository's mock LLM server. It clicks the composer, types, commits an IME composition, pastes through Chromium's clipboard, blurs and refocuses the editor, and submits with Enter. It checks the exact prompt on the wire, verifies that assistant text paints before turn completion, checks the completed 7,305-byte reply, and scrolls the transcript with the wheel.

| Measure | Before turn (bytes) | During streaming (bytes) | After turn and scroll (bytes) |
| --- | ---: | ---: | ---: |
| Wasm linear memory | 16,908,288 | 16,908,288 | 23,396,352 |
| GPU instance buffers | 16,384 | 40,960 | 532,480 |
| GPU atlas textures | 1,048,576 | 1,048,576 | 1,048,576 |
| GPU intermediate path targets | 0 | 0 | 0 |
| Wasm linear memory plus tracked renderer GPU allocations | 17,973,248 | 17,997,824 | 24,977,408 |

Linear memory grew by 6,488,064 bytes over the turn. The atlas stayed at one 1,048,576-byte monochrome texture.

#### Repeated turns

The keyless test defaults to ten turns in the same session. Use `--turns 40` for a longer run and `--color-scheme light|dark` to set the browser's `prefers-color-scheme`. The mock repeats the same streamed answer, and each turn verifies the prompt and cumulative assistant byte count. The test prints each turn's WASM and renderer allocations to stderr before it requires zero additional linear-memory growth after turn 3.

The transcript renders through GPUI's variable-height `ListState` with 512 pixels of overdraw, so only rows near the viewport are laid out and painted. A changed row is re-measured. The scroll anchor keeps its offset when its row survives the change.

During a live turn, arriving work reuses the drawing of unchanged transcript rows and panels. Changes to the whole view, such as appearance or language, redraw it normally. Open tool bodies and retiring rows use the full transcript pass that releases their unused content.

On Linux headless Chromium 158 with SwiftShader, 40-turn runs retained 292,200 bytes of assistant text in both themes. Each theme reached its allocator high-water mark by turn 2 and held it through turn 40:

| Measure | Light (bytes) | Dark (bytes) |
| --- | ---: | ---: |
| WASM linear memory before the first turn | 18,022,400 | 18,022,400 |
| WASM linear memory after turn 1 | 21,495,808 | 21,037,056 |
| WASM linear memory, turns 2 to 40 | 22,216,704 | 21,757,952 |
| GPU instance buffers at turn 40 | 532,480 | 536,576 |
| GPU atlas textures at turn 40 | 1,048,576 | 1,048,576 |
| Renderer scratch capacity at turn 40 | 5,608 | 5,608 |

Two allocation patterns used to break this gate intermittently. GPUI's `#[stacksafe]` layout recursion allocated a 2 MiB stack segment per outermost call on wasm32, and the scene's stable sorts allocated a scratch buffer of half of each primitive list every frame. Small long-lived allocations landed in the freed blocks, so a later request needed new linear memory: 2,162,688 bytes at an unpredictable turn, or 327,680 bytes at turn 24 of one dark run. The client allocator now keeps one freed stack segment for reuse, and the web scene sorts in place.

The same dark run against the previous eager transcript render failed the gate: linear memory was 22,282,240 bytes at turn 2 and reached 24,444,928 bytes at turn 33, because every frame laid out every retained row.

## Client features

Each subsection names the source file that owns the feature and the smoke flag that exercises it.

### Composer menus

In a session, typing `/` opens the oracle command menu above the composer. Add lists File, Goal, Plan and Feedback; Commands lists Compact, Permission, Model and Export; Skills lists the Host skill catalog. The Host rows come from `commands/list` and `skills/list`; File and Model are client rows. A query filters the rows, arrow keys and Enter pick, and Escape dismisses the menu until the draft changes. A command with input, such as `/goal`, is claimed as a link-colored token with its argument hint as inline ghost text; Enter then sends the line through `commands/execute`. An argument-free command runs immediately. A skill inserts `/name `. The `+` button opens the same menu without skills.

Typing `@` lists one workspace directory through `workspaceFiles/list`, folders first, followed by the other listed sessions. Tab or the row chevron drills into a folder, and the header crumbs walk back up. A file or folder inserts an `@path` mention and a session inserts a canonical `@[title](dsh-session:…)` mention. The Rust Host exports neither `fileReferences/list` nor `sessionReferenceResolver/candidates`, so the client filters the directory listing and the session list itself.

The keyless test types `/`, checks that at least eight rows open, filters to Compact, dismisses with Escape, reopens, and runs `/compact` through `commands/execute`.

### Session sidebar

Drag over the transcript to select text, double-click for a word and triple-click for a line; Cmd+C or Ctrl+C copies it. Inside an open work group, Shift-click across a scroll jump collects the missing members of the selection before copying. Whole transcript rows that were never drawn can still be missing from the copy.

The Sessions control loads the latest 128 sessions from the Host. Choose New session to return to the hero or select a saved session to restore its transcript. The browser keeps one active Session follow stream. Run the keyless test with `--sessions true` to verify both paths.

A saved chat opens at its newest page, even if that page starts inside a turn. The Host can include `openingTurn` with the actual start and the omitted usage records; these are not additional transcript events. The window reads earlier pages when the transcript is too short to scroll or the reader reaches the top.

A settled tool call shares the exact-sized text of its history event. The call keeps header facts rather than a second parsed result; cards and plugin views can read the full result from that text.

Closed work rows keep their headers but not their card bodies. Opening a row builds its card; a visible closing row keeps the body until the animation ends. An open body outside the viewport can be rebuilt at the same size when it comes back into view.

Large open work groups keep their full scrollbar extent but draw only members around the visible area. A running group follows the newest member until the reader scrolls up. A height change above the viewport keeps the member at the top in place.

Wheeling the desktop session sidebar or a nested work group, tool card or menu redraws its scrolling part without rebuilding the stationary transcript and other panes. Dragging a scrollbar thumb also keeps the other panes in place.

The divider inside a split dock follows the held pointer without rebuilding the stationary transcript or sidebar. Releasing the divider does not publish an empty transcript quote update.

Scrolling or paging through draft attachments updates the composer instead of rebuilding the stationary panes. Attachment buttons keep their hover fades as cards pass under the pointer.

The conversation turn rail scrolls independently of the transcript. Wheeling outward at an end of the rail leaves its position unchanged.

Dragging the Effort slider keeps the thumb and its animation moving without rebuilding stationary panes. The chosen level is applied on release.

When the transcript drops older rows to stay within its window limit, adjacent rows that need new layout are remeasured together. Rows between separate changes keep their measurements.

Arriving steps and streamed replies can update an established last turn without rebuilding finished turns. A history change or a record that may affect an earlier turn uses the full transcript derivation.

An edit row lists its paths on one line, with one ellipsis if needed. The size and changed-line counts remain visible beyond it. In a finished row, only the visible names of openable files are underlined and clickable; a comma or an empty part of the row still opens or closes the edit details.

The composer keeps its last access label while a newly opened chat is waiting for its own access mode. The stored mode replaces it without moving the letters. The carried label does not check a menu option or change session permissions. An unreadable access projection hides the button until a later read succeeds.

While a stored chat loads, the model and effort also keep the last displayed model rather than resolving a new catalog default. The stored labels replace them without a cross-chat morph. Late Plan, agent mode, pen and Codex controls make room over several frames; the main left controls stay in place when the selected model changes and there is room for both sides.

The window targets 32 MiB of loaded history text per chat. It releases the oldest eligible result bodies outside the visible rows, even within a running turn, but keeps their sequence and headings. If many results need eviction at once, it processes them across successive frames. Opening one loads its original event; a failed load can be retried. Visible and open cards, call and message inputs, and results used by specialized rows or conversation state take priority over the budget. Search and export still read the authoritative Host history.

Opening a stored chat asks for about 4 MiB of history records, keeping at least the newest 50 messages when available. Follow extends a verified preview from its last sequence, sending only the intervening records and then the live stream. If it cannot extend that page, it sends a new authoritative page instead. Callers that omit the byte limit still get the message-aligned window.

A running turn can begin before the loaded history page. Its work and running row stay visible in every transcript view. If an older Host omits the turn's start, the running row shows no elapsed time until it is known.

Assistant progress text appears between work groups while the turn runs, in all transcript views. The model's progress notes are context rows, not prompts, waiting messages, or turn triggers.

The transcript rail has a mark for each turn and for later human messages delivered within it. It appears when there is room beside the text after the right panel takes its space. Hover shows the message and its last settled reply. Clicking an older mark loads the intervening pages and lands on that message, not just its turn. A queued message gets a mark only once delivered. Older Hosts can show the additional marks for messages loaded into the window.

### Workspace switching

Choose a workspace from the hero chip. The selected workspace scopes the sidebar history and supplies the `workspaceId` for the next session. Use `--workspaces true --sessions true` to exercise the workspace picker and restore a session from the selected workspace using the mock.

The Linux workspace-and-sidebar run used 21,233,664 bytes of WASM memory after the turn and after reopening the transcript. The renderer used 532,480 bytes of GPU buffers, 1,048,576 bytes of atlas textures and 3,052 bytes of scratch capacity at both samples.

### Settings

The settings modal reads the profile's appearance preference from the Host and writes Light, Dark or System using the namespace revision. The browser reloads the preference from the Host at startup. Add `--settings true` to the keyless run to verify the write, Escape dismissal, and persistence across a page reload.

On Linux, applying Dark held WASM linear memory at 21,233,664 bytes. The renderer used 532,480 bytes of GPU buffers, 1,048,576 bytes of atlas textures and 3,088 bytes of scratch capacity.

### Files and preview panels

The Files page searches the whole workspace with ripgrep on the Host. `dsh-web` looks for the executable beside itself, as `dsh-web-rg`, `rg` or `resources/ripgrep/rg`, and never uses one from `PATH`. Copy the one from the `@vscode/ripgrep-<platform>` package; without it the page reports that the search failed.

With a session selected, Files opens that session's workspace directory. Open a folder to list it in place, or a file to view it. The page draws at most 2,000 rows. The folder button of a file preview shows the same tree beside the file; drag its left edge to resize it. Arrow keys move between the search field and the rows, and the tree reloads when an open folder changes on disk. A file loads 400 lines at a time; Load more fetches the next part. PNG, JPEG, GIF, WebP, BMP, ICO and SVG files open in an image viewer with zoom and panning; a GIF shows its first frame. Closing the panel releases both. The Host resolves file scope from the session ID.

A file opens as rendered Markdown, highlighted code with line numbers, or plain text. The viewer menu switches between the ones that fit the file; the header also has line wrap, reload and the file tree. Clicking a file in the transcript opens the same preview. Leading YAML front matter shows as a box of fields. HTML files run in a sandboxed frame that the server hosts under `/preview/html/` with its own content security policy, together with the local styles and scripts they name; with developer tools off, the frame shows the page without scripts. The server draws PDF pages (`/api/workspace-file.pdf`) and the client keeps the pictures near the visible part; their text cannot be selected. XLSX, XLS, CSV and TSV files open in a read-only grid with sheet tabs, frozen panes, zoom and copying; formulas show their saved results. Word and PowerPoint files have no viewer yet.

A file that changes on the Host is read again by itself; one that goes away keeps its content under a bar with Reload. A file that cannot be read or shown says why. When the Host has a desktop, the header button opens the file in its default application, and its menu lists the others and the file manager (`session/workspacePathApplications`, `session/openWorkspacePath`).

```bash
node apps/dsh-gpui-web/smoke/composer-e2e.mjs --sessions true --workspaces true --settings true --panels true
```

The Linux panel test opened a directory and a 40-byte text preview. The settled transcript, Files and Preview samples each measured 21,233,664 bytes of WASM linear memory, 532,480 bytes of GPU buffers, 1,048,576 bytes of atlas textures and 3,088 bytes of renderer scratch capacity.

### Terminal

The Start page's **New terminal** card and `Control+backtick` open a terminal tab (`src/app/terminal.rs`); the chevron beside the card title chooses the shell. The pane emulates the screen with the `TerminalEmulator` it shares with the native client and holds two `remote.mux` streams: `terminal/retain` keeps the process for this window and `terminal/attach` carries output down and numbered input up. After a lost connection it attaches again from a full snapshot and never replays earlier input. Closing the tab ends the process. Double-click a tab to rename its terminal.

### Browser

The right sidebar's layout is kept for each session in the browser's storage (`src/app/panels/store.rs`, key `dsh.sidebar-right.gpui.v1.<session>`), so a reload brings back the open tabs, the split, the floating panel, browser addresses and the terminals the Host still runs. Plan and compaction tabs are not kept. Before a new session exists, files and terminals use the scope `workspace:<workspaceId>`, which the Host resolves for registered workspaces only.

A session's chat can stay open in a right-sidebar tab (`src/app/side_chat.rs`): use "Open in sidebar" on a subagent in the session panel, or drag a session row from the left sidebar onto the right side. The tab holds a second `Hero` that draws only the chat column; files, diffs, links and other sessions opened from it go to the window's own `Hero`. Window shortcuts stay with the main chat. A subagent's message box takes images but no other files, commands or references, and has no model menu; its images travel inside `subagents/prompt`.

Word and PowerPoint files are shown as PDF pages. When opening an Office preview, the Host first looks for the native helper's `prebuilds.json` in `dsh-web-office` beside its executable. A standalone `dsh-web` can use a copy of or symlink to the engine package there. If that folder has no valid manifest, the Host looks in `$DSH_RUNTIME_DIR/node_modules/@deepseek-ai/libreoffice-kit-<platform>`. The installed macOS app sets `DSH_RUNTIME_DIR` to its bundled Resources directory. If neither location provides a valid manifest, the preview says that Office previews are unavailable. Fonts a document names and no installed font provides (`apps/web/src/office_fonts.rs`) are replaced with an installed relative and listed under the warning button in the preview's toolbar.

The Start page's **Browser** card and `Option+Command+T` open a Browser tab (`src/app/browser.rs`). Navigation, address validation and history come from `dsh-client-ui-sidebar-browser`; the page is a sandboxed iframe placed over the canvas. Each frame the pane moves the iframe to its viewport and cuts out, with `clip-path`, the mouse-blocking elements and the tooltip GPUI draws in front (`Window::occlusions_above`). Switching tabs or Sessions hides the iframe and keeps its document. The Host's `frame-src http: https:` policy admits the pages, and sites that forbid framing stay blank. Pages are not restored after a browser reload.

### Known gaps against the oracle

- The approval, question, plan review, todo, goal, plan chip and feedback cards follow the oracle source but have not been compared against live oracle screenshots. `composer-e2e.mjs` only asserts that the `cards` counters stay idle after a plain turn.
- Clicking the edited-files card or a file row opens that file's turn diff (`workspaceChanges/diff`) in the right sidebar as plain `+`/`-` lines. There is no split view and no hover preview. The diff and plan tabs are not exercised by the smoke.
- "View full plan" opens the plan Markdown in a sidebar tab.
- `composer-e2e.mjs --turns 3` and `--turns 40` (light and dark) pass. One earlier dark run failed the linear-memory growth check and three reruns passed, so that gate is intermittently flaky.

## Global panels

Sessions and workspaces are reordered by dragging their rows. A Session moves within its group, pinned ones among themselves, and the first move switches the view to Manual order. That order is kept in the browser with the view options (`src/app/session_order.rs`, key `dsh.workspace.view.v5`). A workspace moves among workspaces of the same parent through `workspace/insertBefore`, so the Host keeps its place. Double-click a Session title to rename it.

Features the original client does not have: a session Trash, selection mode with bulk archive and bulk delete, and Delete session in the row and header `…` menus.

Delete session (row menu, header menu and the selection bar) moves Sessions to the Trash after a confirmation that names the retention. `session/delete` and `session/deleteMany` stop the Session, its subagents and its background jobs, then record the Session as trashed; its log, workspace entry and order stay, and it leaves every list. A toast offers Undo, which calls `session/restoreMany`. The Trash row in the sidebar (`src/app/trash.rs`) shows the number of trashed Sessions and opens the Trash page: title, the retention from `session/trashList`, and one row per Session with its workspace, when it was deleted and the days left. Rows have checkboxes (Shift-click selects a range), Restore and Delete forever on hover, a select-all bar with Restore and Delete forever for the selection, and Restore all and Empty trash when nothing is selected. Escape clears the selection; Delete or Backspace asks to delete the selection forever. Delete forever, Empty trash and automatic purging call `session/purge` or `session/purgeMany`, which remove the logs of the Session and its subagents, its schedule rows, spill files and terminals, and then the attachment objects no remaining log references. Forks, other Sessions and workspace files stay. The Host purges Sessions trashed longer than `DSH_TRASH_RETENTION_DAYS` (default 30) at startup and once a day, and keeps unreferenced attachment objects younger than `DSH_ATTACHMENT_SWEEP_GRACE_SECONDS` (default 86400).

Purging is safe against work that is still running. A trashed Session and every subagent under it refuse `session/prompt`, `session/selectModel`, `session/updateQueue`, `session/fork` and `subagents/prompt` with `session/trashed`, so a client that still shows it cannot restart its agent. The purge stops the Session tree, then deletes subagents before their parent and reads the tree again before deleting the root, so a subagent created during the purge is removed too. A log whose writer is still closing is retried with backoff; one that a late write recreated is deleted again. The trash entry goes last, so a purge interrupted by a failure or a crash keeps the Session in the Trash and the next purge finishes it. The original client cannot delete Sessions at all.

Selection mode (view menu, Select sessions) checks Sessions in the sidebar; its bar has a select-all checkbox with the count, Archive or Unarchive, Delete (to the Trash) and close.

A sent message appears in the transcript at once and leaves the composer. The local copy goes away when the Session log, or the steering inbox, holds a message with the same request id. If the Host refuses the request, the text returns to the composer above anything typed since. A submitted question card leaves a bubble with each question and its answer. Steered messages wait as bubbles under the running status until the agent reads them. Stop keeps steered and queued messages waiting; the next message starts the turn that reads them.

The sidebar's Plugins and Automation tasks rows open full-page panels (`src/app/pages.rs`) in the main column; opening a Session returns to the conversation. The Plugins page (`src/app/plugins_page.rs`) runs the shared plugin-manager reducer and page over `pluginManager/*`, `pluginInventory/list`, `settings/describe` and `settings/mutate`. The Automation tasks page (`src/app/automation_page.rs`) reads `schedule/catalog` and writes `schedule/create`, `schedule/edit`, `schedule/run`, `schedule/deleteInactive` and `schedule/history`. `window.dshGpui.pages()` reports the active panel, package and task counts, and open menu rows.

The automation editor (`src/app/automation_page/editor.rs`) fills the shared field shells with `ComposerInput` entities for the name, instruction and custom rule, and opens select, date and clock popovers at the clicked trigger through `render_task_editor_fields_with`. The popover hangs from the pointer position at the click, not from the trigger's bounds, and its surfaces are flattened onto the page base.

The Trajectory tab (`src/app/trajectory.rs`) hosts `TrajectoryView` from `dsh-client-ui-trajectory`: the toolbar, timeline, ledger and inspector. While the tab is open it follows the session itself. `src/app/trajectory_feed.rs` replays the durable events and live assistant deltas through the crate's event definitions, at most every 80 ms, and covers the latest 400 messages; older history is not loaded. The composer floats over the ledger, and its measured height is the space the ledger keeps free at its end. Duration and JSON string wrapping persist in local storage under the original client's keys. Inspect on a tool card opens the tab at that call.

The footer account menu's Sign in opens the shared `AccountUi` dialog (`src/app/account.rs`). It drives `account/getState`, `account/startSignIn`, `account/cancelSignIn` and `account/signOut`, polls `account/getState` once a second while an attempt is open, and opens the authorization URL in a new tab. Avatar, profile and balance reads and the `$events` account stream are not wired.

`composer-e2e.mjs --pages true` opens Plugins and Automation tasks and asserts that `pluginInventory/list` and `schedule/catalog` answer ok. It then drives the create menu, the manual editor inputs, each popover, the More menu, the account menu, and the Sign in dialog's `account/startSignIn` request, asserting that each step repaints. Add `--debug-shots <dir>` to save screenshots.

`failure-e2e.mjs` runs one mock-model scenario per Host: a 429 with `retry-after` then success, a mid-stream disconnect, repeated 5xx, 401, quota, context overflow and max tokens. It asserts the `retryRows`, `turnErrorRows` and `maxTokensRows` counters. A last scenario kills the Host and restarts it on the same port, asserting that the `connectionPill` counter appears and clears. The page reconnects with the backoff in `src/app/connection.rs` (500 ms doubling to 10 s, 50-100% jitter). The sidebar pill reads Reconnecting, then Connected for two seconds. The restarted Host issues a new launch token, so the script logs in again before expecting recovery. Run `cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock` first; `--only <name>`, `--color-scheme dark` and `--debug-shots <dir>` narrow the run.

### Custom providers (NVIDIA NIM)

`dsh-web` reads the profile patch layer `$DSH_HOME/profiles/web/cordis.patch.yml` like the TypeScript Host, so a custom OpenAI-compatible provider needs no code. Without this entry, `session/selectModel` answers `session/model-unavailable` for a NIM model because the catalog lists only the DeepSeek providers. The entry below adds the provider, and `NVIDIA_NIM_API_KEY` must be set for the Host process:

```yaml
- id: llm-pi-ai
  config:
    providers:
      nvidia:
        displayName: NVIDIA NIM
        apiKeyEnv: NVIDIA_NIM_API_KEY
        api: openai-completions
        baseURL: https://integrate.api.nvidia.com/v1
        models:
          - id: nvidia/nemotron-3.5-bolt-e4b
            name: Nemotron 3.5 Bolt E4B
            input: [text]
```

Calling `session/selectModel` once with `provider: nvidia` saves it as the default for new sessions.

### Known gaps

- Models: the page is the shared `dsh-client-ui-settings-models` section. OAuth sign-in cards appear only for providers that the Host reports as OAuth-capable.
- Remote connection: only the access address and the one-time login QR code are shown. Pairing requests, cancelling a ticket and ticket expiry are not ported.
- Shortcuts: the dialog lists the commands this client implements (`COMMANDS` in `src/app/shortcuts_web.rs`) because `dsh-client-shortcuts` does not build for wasm.

## PTC smoke test

`smoke/ptc-e2e.mjs` runs the `ptc` preset against the keyless mock model. The mock's `run_code_success` behavior (`--run-code-calls <n>`) emits a `run_code` call whose program makes `n` sequential `tools.bash` sub-calls. The test asserts the durable `tool/ptc-dispatch-start` and `tool/ptc-dispatch` events (`<callId>:ptc:<n>` sub-call ids, settle events in submission order) and writes light or dark screenshots of the nested transcript rows with `--shots <dir>`.

```bash
cargo build -p dsh-gpui-web --features composer-e2e --bin dsh-gpui-web-llm-mock
node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --calls 3 --color-scheme dark --shots /tmp/ptc-shots
node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --sandbox unavailable
```

The default run sets `DSH_PERMISSION_MODE=danger-full-access`. `--sandbox unavailable` keeps the `workspace-write` default and expects `code run failed (sandbox-unavailable)` on hosts without bubblewrap or Landlock, the same failure the TypeScript executor reports.

## Parity with the original client

The TypeScript web client (`apps/cli` `web`, the oracle) is the reference for layout, copy, motion and Host calls. [`parity/README.md`](parity/README.md) describes the scripts that drive both clients with the same input and put their screenshots side by side; [`parity/KEYFRAMES.md`](parity/KEYFRAMES.md) lists the oracle's CSS animations.

A typical comparison run:

1. Start the mock model: `node apps/dsh-gpui-web/parity/mock.cjs` (port 3099).
2. Give each client its own `DSH_HOME` whose `profiles/web/cordis.patch.yml` adds a `mock` provider (`api: openai-completions`, `baseURL: http://127.0.0.1:3099/v1`, `contextWindow` of at least 16,000) and selects it with `agent-default-model`.
3. Start the oracle on port 3091 with its output in `$PARITY_DIR/ref.log`, and `dsh-web` on port 3092 with its output in `$PARITY_DIR/lab.log`.
4. Run the same operations against each: `node parity/wc.cjs ref <tag> <ops…>` and `node parity/wc.cjs lab <tag> <ops…>`, then compare the screenshots in `$PARITY_DIR/cmp/`.

The mock speaks only `/chat/completions`, so the DeepSeek provider, which uses another protocol, ends every turn with a stream error against it. Headless Chromium hides native scrollbars; a custom scrollbar visible only in the GPUI client is not a difference.

Additions that the oracle does not have are listed under [Global panels](#global-panels): the session Trash, selection mode with bulk archive and delete, and Delete session in the row and header menus.

## Secrets

`dsh-web` follows the oracle's handling of keys and other secrets. Details of the Host side are in [`../web/README.md`](../web/README.md#secrets).

- Settings reads never contain secret values. Secret fields are removed from `settings/describe` and namespace reads and reported only as `{ path, set }`.
- API keys typed into Settings go to the credentials store, never into `settings.json`. The client shows a stored key as set without reading it back.
- Settings, the account store and the credentials store are written atomically with mode `0600`.
- Model routes read keys by reference (`apiKeyEnv` or a credentials reference), so profile files hold names, not values.

## Troubleshooting

- **A rebuilt client does not change.** `dsh-web` keeps the dist directory in memory; restart it after each `dsh-gpui-web-build`. If cargo reports nothing to do after an edit, `touch` the edited file and build again.
- **"No space left on device" during a build.** Remove `rust/target/*/incremental` and `rust/target/wasm/*/incremental`; they are rebuilt on demand. Set `CARGO_INCREMENTAL=0` for one-off test runs.
- **The mock model is refused in the model menu.** The provider entry needs `api: openai-completions`; the Settings → Models page shows the validation error.
- **Every mock turn ends with `CONTEXT_WINDOW_EXCEEDED`.** Raise the mock model's `contextWindow`; 8,000 is too small for the system prompt.
- **The page shows only the canvas background.** Open the token-bearing URL that `dsh-web` prints before `/gpui/`; the client needs the login cookie.
- **A site in the Browser tab stays blank.** The site forbids framing; the client cannot show it.
