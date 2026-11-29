# right-sidebar-panels validation evidence

- Lane: `right-sidebar-panels`
- Status: **fail** — 4 oracle-parity defects; fresh-binary runtime evidence completed for the reachable guide/terminal surfaces
- Central commit: `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` (`2026-11-28T19:33:28-08:00`)
- Oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Binary: `/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui`
- Binary built at: `2026-11-29T03:47:29Z`
- Binary sha256: `c6f6ed43f97e300dc4816310c1804ae33245baafcd71d496192b7663b425509a` (matches manifest)
- Launch: `2026-11-29T04:14:51.102369Z`; backend ready by `2026-11-29T04:14:52.976338Z`
- Final screenshot: `2026-11-29T04:15:11Z` approximate; exact per-shot UTC values are in `logs/runtime-actions.jsonl`

## Freshness, runtime scope, and cleanup

The parent Rust checkout HEAD was stale (`57a22bc1c9747bb065bf72aa8a7435697f503641`), so Rust evidence was extracted from exact `git show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path>` blobs. Small line-numbered excerpts are retained under `excerpts/`; full source copies were removed after the fleet disk-critical correction.

The fleet manifest appeared at `2026-11-29T03:48:11Z` (`logs/manifest-poll.log`). `logs/binary-verification.json` records sha256/size/mtime verification for both published binaries. The GUI run was serialized through `/tmp/dsh40-ui-lock`; stale locks were removed only after owner/driver pids were verified dead (`logs/ui-lock.log`).

The final runtime used an isolated temporary profile/workspace under `/tmp/dsh40-right-sidebar-runtime`, then deleted it. `runtime-summary.json` records `runtime_state_removed: true` and process exit `0`. Because the shared immutable legacy payload cache had already been cleaned by another lane, the successful final run used the minimal native runtime probe (`runtime_probe: minimal-native-runtime`). That is a fidelity caveat for broad Host behavior, but it did boot the backend, materialize the seeded workspace, render the right sidebar, create bash terminals, and execute typed shell input. No payload cache, node_modules, binary, target directory, or isolated-home copy remains in this artifact.

## Runtime screenshots

Window-only screenshots are in `screenshots/`; hashes and exact timestamps are in `logs/runtime-actions.jsonl` and `runtime-summary.json`.

1. `01-start-guide.png` — fresh Rust Start guide in the right sidebar. It visibly shows **Workspace files**, **New terminal**, and **More tools** only. There is no Browser card.
2. `02-shell-menu.png` / `03-terminal-open.png` — the first chevron attempt opened a bash terminal before a menu capture; these are evidence of the driver path, not proof of the shell chooser rows.
3. `03b-terminal-shortcut.png` — Ctrl-Backquote opened/focused another bash terminal.
4. `04-shell-prompt-echo.png` — the terminal shows output `RSP_SHELL_OK` and a fresh `bash-5.3$` prompt after typing `echo RSP_SHELL_OK` plus Enter.

## Pass/fail matrix

| Surface/check | Result | Evidence |
|---|---:|---|
| Browser guide card visible and Browser reachable through guide/menu/shortcut | **fail** | RSP-001; statically empty guide/menu registration plus runtime `01-start-guide.png` showing no Browser card |
| Browser panel mounts a real web carrier, loads URLs, completes loading, renders content | **fail** | RSP-002; Rust memory frame explicitly has no renderer and no carrier consumer/completion path |
| Browser restore/invalid-address chrome static copy exists | static-partial | toolbar/state chrome exists, but fresh product UI cannot open it and load completion is impossible because RSP-002 |
| Terminal missing-terminal recovery state | **fail** | RSP-003; standalone Rust view is unused by integrated GPUI path |
| Unknown tab kind fallback and empty pane copy | **fail** | RSP-004; unknown/empty active-tab fallthrough renders the Start guide instead of oracle unavailable/empty state |
| Shell chooser loading/retry/empty/selection rows | static-pass-runtime-unverified | Rust `main.rs:13841-13948` mechanically mirrors oracle `TerminalGuide.tsx:50-76`; runtime click opened the terminal before the menu was captured, so no chooser interaction verdict |
| Interactive shell prompt input | **pass-runtime-input** | `04-shell-prompt-echo.png` shows `RSP_SHELL_OK` and a returned bash prompt in the manifest-verified fresh binary |
| Terminal resize/scrollback | runtime-unverified | static resize/input code exists, but no separate resize/scrollback soak was run |

## Defects and reproduction

### RSP-001 — Browser is absent from right-sidebar access paths (critical)

**Oracle.** `packages/client/ui-sidebar-browser/src/client/definition.tsx:15-26` registers kind `browser`, `multiple: true`, and guide card `new`; `packages/client/ui-sidebar-browser/src/client/index.ts:46-65` registers `browser.new` as primary+T; `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-160` displays visible registered guide entries.

**Rust at central commit.** `rust/apps/dsh-gpui/src/main.rs:14007-14100` renders only Files and Terminal guide cards; line 14154 constructs `let menu_entries: [SidebarMenuEntry<'_>; 0] = []`; lines 14161-14166 contain browser dispatch unreachable from menu entries; keybindings around `18096-18098`/`18152-18154` bind `secondary-t` to NewTerminal and Ctrl-Backquote to terminal, with no `browser.new` binding.

**Runtime confirmation.** `screenshots/01-start-guide.png` shows the fresh Rust guide with Workspace files, New terminal, and More tools only; no Browser card.

**Reproduction.** Fresh native GPUI session → open right sidebar Start guide. Oracle shows a Browser guide card and browser.new shortcut; Rust shows only Workspace files/New terminal/More tools, and More tools is populated from an empty entries array, so Browser cannot be opened from fresh product UI.

**Evidence files.** `excerpts/rust-main-right-guide-and-menu.txt`, `excerpts/rust-main-keybindings.txt`, `excerpts/oracle-browser-definition.txt`, `excerpts/oracle-browser-shortcut.txt`, `screenshots/01-start-guide.png`, `logs/static-checks.log`.

### RSP-002 — Browser panel has no real carrier/rendering path (critical)

**Oracle.** `packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:62-70` mounts a real page carrier into the viewport and lines 116-128 place that viewport plus start/loading placeholders; `IframeImpl.ts:84-89` sends navigation requests to the presentation; `ElectronWebViewImpl.ts:52-85` creates/loads a real webview guest.

**Rust at central commit.** `rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:64-69` explicitly says `MemoryBrowserFrame` does not render web content; lines 214-221 only push generation-tagged pending requests. The GPUI app/view have no production consumer of `pending_requests` and no production `handle_loaded`/`handle_load_failed` completion integration (`logs/static-checks.log`). `view.rs:280-303` renders an empty native viewport that can only show the loading string.

**Reproduction.** If a Browser tab is restored or opened programmatically, enter `example.com` and submit. Oracle loads the page and clears loading through carrier load events; Rust leaves a blank viewport/loading state forever because no carrier consumes requests or reports completion. Fresh product UI cannot even open the tab because RSP-001.

**Evidence files.** `excerpts/rust-browser-frame-no-renderer.txt`, `excerpts/rust-browser-empty-viewport.txt`, `excerpts/oracle-browser-body.txt`, `logs/static-checks.log`.

### RSP-003 — Integrated terminal missing-terminal recovery state is absent (major)

**Oracle.** `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45` returns a dedicated centered `missingTerminal` state with terminal artwork, `role=alert` message, and primary New terminal button.

**Rust at central commit.** `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:263-303` implements that state in `TerminalBodyView`, but `TerminalBodyView` is never referenced by `rust/apps/dsh-gpui/src/main.rs` (`logs/static-checks.log`). The integrated path has no `missingTerminal`/`MissingTerminal` match and instead renders generic terminal rows/status around `main.rs:13407-13645` plus an error footer at `13646-13659`.

**Reproduction.** Open a terminal tab, then remove/kill its backing terminal or restore a tab whose terminal id no longer exists so the controller reports `missingTerminal`. Oracle shows the centered recovery state; Rust falls through to a blank/stale terminal screen plus footer error and lacks the oracle primary New terminal recovery layout.

**Evidence files.** `excerpts/rust-main-terminal-render.txt`, `excerpts/rust-terminal-standalone-missing-state.txt`, `excerpts/oracle-terminal-missing-and-fit.txt`, `logs/static-checks.log`.

### RSP-004 — Unknown/empty right-sidebar content falls through to Start guide (major)

**Oracle.** `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:231-248` documents and renders `tab.unavailable` for a kind with no registrant; lines 359-369 delegate empty panes to DockLayout with labels; `locales.ts:78` and `:93` define `Empty pane` and `Nothing here can view this kind of content yet.`

**Rust at central commit.** `rust/apps/dsh-gpui/src/main.rs:13775-13786` handles only files/browser specially; the final `else` at `13787-14225` renders the Start guide for every other condition, including an unknown plugin tab kind and `active_tab_kind == None` when a pane has no active tab. Some empty-pane paths are partly masked because the controller removes/reseeds panes, but unknown restored/plugin tab kinds remain affected.

**Reproduction.** Restore/open a right-sidebar tab whose plugin kind is absent. Oracle shows `Nothing here can view this kind of content yet.`; Rust incorrectly shows the Start guide, making missing content look like a valid guide tab.

**Evidence files.** `excerpts/rust-main-sidebar-fallthrough-and-shell-menu.txt`, `excerpts/oracle-sidebar-unavailable.txt`, `excerpts/oracle-sidebar-locales.txt`.

## Positive runtime evidence: shell prompt

The oracle terminal screen sends xterm data to `model.write` with typed-input detection at `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:72-124`. Rust input mapping exists at `rust/apps/dsh-gpui/src/main.rs:11680-11735`. In the fresh binary run, Ctrl-Backquote opened a bash terminal and typing `echo RSP_SHELL_OK` followed by Enter produced visible output `RSP_SHELL_OK` and a fresh `bash-5.3$` prompt (`screenshots/04-shell-prompt-echo.png`). This validates basic interactive shell prompt input; it does not soak resize, scrollback, bracketed paste, mouse/alt-screen behavior, or shell chooser rows.

## Exact command/evidence log

- Static extraction: `git -C /Users/devin/repos/deepseek-harness-gpui show b94d86436aaa20a324f00ddacd43788c1bc2ffb0:<path> | nl -ba`, reduced to small excerpts under `excerpts/`.
- Oracle extraction: `nl -ba /Users/devin/repos/deepseek-harness/<oracle-path>`, reduced to small excerpts under `excerpts/`.
- Mechanical searches: `logs/static-checks.log`.
- Manifest polling: `logs/manifest-poll.log`.
- Binary verification: `logs/binary-verification.json`.
- GUI serialization: `/tmp/dsh40-ui-lock`, with stale-lock verification in `logs/ui-lock.log`.
- Runtime driver: `python3 driver/right_sidebar_runtime.py` while holding the UI lock; exact GUI actions are in `logs/runtime-actions.jsonl` and summary in `runtime-summary.json`.

## Non-actions

No product source files were edited; no commits, pushes, PRs, branch switches, worktrees, cargo builds, broad test suites, or dependency installs were performed. Temporary `/tmp/dsh40-right-sidebar-runtime` and `/tmp/giterr` were removed. No payload cache, node_modules, binary, target directory, or isolated-home copy remains in this artifact.
