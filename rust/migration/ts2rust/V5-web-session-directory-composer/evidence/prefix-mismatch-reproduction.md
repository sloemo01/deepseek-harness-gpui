# V5 pre-fix mismatch reproduction

Date: 2026-11-28
Branch: `vm5-visual5/V5-web-session-directory-composer`
Base validated visual integration: `ac284e436625400ce8b23bb55aabce2c98c4cc41`

Oracle sources were read-only under `/Users/devin/repos/deepseek-harness/packages`. Rust sources are in this worktree. This is exact DOM/state/source evidence rather than a screenshot claim: the production browser backend still lacks live agent-loop composition, so a visual browser pass cannot honestly exercise active transcript behavior end to end in this lane.

## Reproduced blocking mismatches before editing

| Blocking surface | TypeScript/React oracle contract | Rust pre-fix fact | Reproduction |
| --- | --- | --- | --- |
| Real session rows, statuses, pin/archive state | `packages/client/ui-workspace/src/client/rows/Rows.tsx` SessionNodeItem renders `wr-sessionRow`, live status dots, pinned indicator, archived styling, context-menu trigger, row actions | `rust/crates/client/web/src/browser_app.rs` lines 902-934 rendered title/time/ellipsis only; `SessionRow` lines 162-172 had no `pinned`/`archived`/unread/pending fields and no action behavior | static DOM diff: no `wr-pinIndicator`, no `wr-archived`, no menu target, no pin/archive RPC |
| Pin/archive/rename/search | `session-actions/context-menus.tsx` lines 304-345 registers pin, rename, mark, fork, copy id, archive in that order; `WorkspaceBrowser.tsx` owns expanded search and Host `session/search` | pre-fix Rust had no context menu at all, no rename dialog component, search button at `browser_app.rs` line 1200 had no click handler, backend had no `session/search` registration | clicking search/ellipsis could only no-op; right-click opened the browser-native menu; exact product action surface absent |
| Active transcript projection | oracle chat projection materializes session event turns and preserves elapsed-time semantics (`ui-chat` conversation-nodes README lines 94-106) | `browser_app.rs` lines 699-746 reduced events to flat user/assistant text and lines 1361-1384 rendered only bubbles/text | event shapes such as tool calls, turn status, elapsed time, steering and disconnect hold were absent |
| Composer catalog/layout/model/permission seats | oracle `InputBar.tsx` has exact tool/mode/catalog rows and portal menus | Rust `browser_app.rs` lines 1327-1416 had model/permission/preset seats, but menus were absolute in-anchor DIVs without portal collision behavior and model typeahead was only the input filter | menu geometry could clip in the composer/sidebar and printable-key typeahead did not move focus |
| Directory picker | oracle `DirectoryBrowser.tsx` lines 1-33 requires selection-path breadcrumb plus click-to-edit full path, one/two-pane Miller behavior, hidden filtering, new-folder selection | Rust `browser_app.rs` lines 942-1057 rendered crumbs and two columns but the edit zone at line 982 was empty, child rows at lines 1001-1005 were non-clickable, and created folders were not selected/advanced | click in the empty crumb zone did nothing; clicking a right-pane row did not descend; new folder creation refreshed but did not select the created folder |
| Menu portal/collision/typeahead/submenus | oracle ui-primitives `Menu.tsx` uses createPortal in portal mode, CSS anchor positioning/collision data, printable typeahead, ArrowRight/ArrowLeft submenu traversal | pre-fix Rust menus were inline absolute boxes (`browser_shell.css` lines 3600+, 6085+) and `menu_keydown` lines 1230-1279 only handled arrows/Home/End | menus had no viewport collision correction, no printable-key typeahead, no submenu traversal model |

## Backend/protocol pre-fix fact

`rust/apps/web/src/backend.rs` registered pin/archive/unpin/unarchive and `session/rename`, but the client never called them. It did not register `workspace/state` or `session/search`; `session/prompt` remained outside this visual lane and is separately owned by the backend prompt composition lane. No evidence in this file masks that blocker.
