# right-sidebar-panels-residual validation evidence

Lane: `right-sidebar-panels-residual`  
Status: **fail** — 8 distinct defects at exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` (central integration baseline `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`).  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Freshness and runtime serialization

- Manifest: `/Users/devin/dsh-fleet44-runtime/build-manifest.json`, `candidate_commit` exactly `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`; copied verification in `logs/binary-verification.json`.
- `dsh-gpui` built at `2026-11-29T05:19:43.209565+00:00`; sha256 `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8`, size `57,649,424`, verified before launch.
- Launch: `2026-11-29T05:26:10.247405Z`; backend Ready: `2026-11-29T05:26:11.429500Z`; final screenshot: `2026-11-29T05:26:27.807310Z`; process exit `0` at `2026-11-29T05:26:30.242914Z`.
- Runtime used `/tmp/dsh44-right-sidebar-panels-runtime`, the minimal native runtime probe, and isolated profile/workspace directories; the driver removed that tree (`runtime_state_removed=true`). No payload cache, binary, node_modules, target directory, or large runtime state is in this artifact.
- GUI serialization used `/tmp/dsh44-runtime-lock`. The initially encountered lock owner pid `9394` was verified dead with no child process before replacing the stale lock (`logs/ui-lock.log`). The second driver run completed cleanly. Before post-processing, another lane (`right-sidebar-start-cards-residual`) owned the lock, so this lane did not delete that live lock.

## Runtime evidence

Window-only screenshots (1280×820, window global origin x=160/y=190):

1. `screenshots/01-start-guide.png` — Start guide shows only **Workspace files**, **New terminal**, and **More tools**. There is no Browser card. Workspace files visibly uses the hardcoded `⌥⌘P` chip. The guide cards are 380px wide and vertically arranged with the oracle's basic card geometry, but the missing Browser card changes order/spacing.
2. `screenshots/02-shell-menu.png` — shell chooser opens with `zsh` selected and a `bash` row, confirming runtime row rendering.
3. `screenshots/03-terminal-open.png` / `03b-terminal-shortcut.png` — terminals open; the active fresh terminal displays `This view is read-only. Take control` even though a new oracle attachment owns input control.
4. `screenshots/04-shell-prompt-echo.png` — after clicking **Take control**, focusing the terminal, typing `echo RSP44_SHELL_OK`, and Enter, output `RSP44_SHELL_OK` and a fresh zsh prompt are visible. Thus interactive input is functional after recovery, but the default writability state is regressed/changed from fleet40.
5. `screenshots/04a-readonly-before-control.png` — preserved first-run evidence of the same read-only state before the improved second drive.

Exact action times, clicks, hashes, and bytes are in `logs/runtime-actions.jsonl`; summary data is in `runtime-summary.json`.

## Exact sidebar geometry

Runtime geometry at 1280px window width: the right panel begins at x=704 in window coordinates in `04-shell-prompt-echo.png`, matching the oracle first-open ratio `0.45` (`576px`) from `packages/client/ui-layout/src/client/columns.ts:27-31`; it reaches the right edge. Start cards are visually 380px wide (`x≈803..1182`) and use the oracle's 14px gaps, 20px horizontal/14px vertical padding, 56px minimum height, 26px icon boxes, and 380px max-width column. Those base constants pass.

However the default vertical sequence is wrong because the Browser card is absent. Oracle desktop order is Workspace files (order 10), New terminal (20), Browser (30), More tools. Candidate order is Workspace files, New terminal, More tools. The omitted described Browser card removes about 80px of column height (66px card + 14px following gap), shifting centered positions exactly as fleet40 described. This is the geometry manifestation of RSP-001, not a separate counted defect.

## Defect classifications

| id | fleet40 overlap | classification | result |
|---|---|---|---|
| RSP-001 | right-sidebar-panels RSP-001 and start-cards D1 | residual/changed | Browser rendering/open helpers and artwork now exist, but fresh access paths remain absent: no guide card, no `browser.new` keybinding, empty More entries. Runtime confirms no Browser card. |
| RSP-002 | right-sidebar-panels RSP-002 | residual | `MemoryBrowserFrame` still only queues `BrowserRenderRequest`; no production carrier consumer or load-completion integration exists. |
| RSP-003 | right-sidebar-panels RSP-003 | residual | standalone `TerminalBodyView` missing state remains unused by integrated `main.rs`; no `MissingTerminal` reference in integrated path. |
| RSP-004 | right-sidebar-panels RSP-004 | residual | unknown/empty active tab kinds still enter the Start-guide `else` branch rather than oracle unavailable/empty states. |
| GEO-002 | start-cards D2 | residual | Workspace files shortcut remains hardcoded to web `⌥⌘P`; desktop oracle is `⌘P` and native effective binding is `secondary-shift-f`. |
| GEO-003 | start-cards D3 | residual | guide still uses plain `justify_center`, not oracle `justify-content: safe center`. |
| GEO-004 | start-cards D4 | residual | `open_dock_page` still returns early for an existing page before closing the source guide. |
| TERM-001 | fleet40 shell-prompt pass | new/changed regression | fresh terminal opens read-only and requires Take control before input; after recovery echo succeeds. Minimal-runtime caveat recorded. |

Detailed oracle/Rust file+line references and reproduction steps for every defect are in `result.json`; machine rows are in `pass-fail-matrix.json`.

## Mechanical source evidence

Small numbered extracts are in `excerpts/`. Key exact-candidate facts:

- `rust/apps/dsh-gpui/src/main.rs:16237-16331` renders files then terminal and no Browser card; `16332-16456` immediately renders More tools.
- `main.rs:16385` constructs `let menu_entries: [SidebarMenuEntry<'_>; 0] = []`; browser dispatch at `16395-16396` is therefore unreachable from menu entries.
- `main.rs:20964-20997` binds terminal/files keys but no `browser.new`.
- `main.rs:13780-13798`, `15439`, and `16006-16017` now contain Browser page/view integration, so RSP-001 is narrower than fleet40 but not fixed.
- `ui-sidebar-browser/frame.rs:121-123` exposes `pending_requests`, `177-190` exposes completion methods, and `214-221` only pushes requests. `logs/static-checks.log` shows no production consumer outside tests/frame/controller.
- `ui-sidebar-browser/view.rs:296-318` draws a native empty viewport with only loading text; start/restore chrome exists at `320-386` but cannot become a real browser.
- `ui-sidebar-terminal/view.rs:263-303` has the oracle-like missing-terminal state, but exact-candidate grep finds no `TerminalBodyView` or `MissingTerminal` reference in integrated `main.rs`.
- `main.rs:16018` is the fallthrough that renders the Start guide for unknown kinds and `active_tab_kind == None`.

## Commands

See `commands.txt`, `logs/static-checks.log`, `logs/binary-verification.json`, and `logs/runtime-actions.jsonl`. No product source was edited; no commit, push, PR, branch switch, cargo build, broad test suite, dependency install, or extra worktree occurred.
